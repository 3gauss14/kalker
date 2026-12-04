use super::{count, err, finite, uint, vec_value};
use crate::{errors::KalkError, kalk_value::KalkValue};
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct C(pub f64, pub f64);
impl C {
    pub fn from(v: &KalkValue) -> Result<Self, KalkError> {
        finite(v)?;
        let z = Self(v.to_f64(), v.imaginary_to_f64());
        z.checked()
    }
    pub fn checked(self) -> Result<Self, KalkError> {
        if self.0.is_finite() && self.1.is_finite() {
            Ok(self)
        } else {
            Err(err("Non-finite binary64 numerical result"))
        }
    }
    pub fn value(self) -> Result<KalkValue, KalkError> {
        self.checked()
            .map(|z| KalkValue::Number(crate::float!(z.0), crate::float!(z.1), None))
    }
    pub fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    pub fn scale(self, h: f64) -> Self {
        Self(self.0 * h, self.1 * h)
    }
    fn cis(t: f64) -> Self {
        let (s, c) = t.sin_cos();
        Self(c, s)
    }
    pub fn add(self, z: Self) -> Self {
        Self(self.0 + z.0, self.1 + z.1)
    }
    pub fn sub(self, z: Self) -> Self {
        Self(self.0 - z.0, self.1 - z.1)
    }
    pub fn mul(self, z: Self) -> Self {
        Self(self.0 * z.0 - self.1 * z.1, self.0 * z.1 + self.1 * z.0)
    }
}
pub(super) fn values(x: &KalkValue) -> Result<Vec<C>, KalkError> {
    vec_value(x)?.iter().map(C::from).collect()
}
pub(super) fn result(v: impl IntoIterator<Item = C>) -> Result<KalkValue, KalkError> {
    Ok(KalkValue::Vector(
        v.into_iter().map(C::value).collect::<Result<_, _>>()?,
    ))
}
pub(super) fn supports(name: &str) -> bool {
    matches!(
        name,
        "fft" | "ifft" | "dft" | "idft" | "convolve" | "window" | "spectrum"
    )
}

fn transform(mut a: Vec<C>, inverse: bool, direct: bool) -> Result<Vec<C>, KalkError> {
    let n = a.len();
    let sign = if inverse { 1. } else { -1. };
    if direct || !n.is_power_of_two() {
        if n > 2048 {
            return Err(err(
                "Direct DFT is limited to 2048 points; above that use a power-of-two FFT grid",
            ));
        }
        let output = (0..n)
            .map(|k| {
                let mut s = C::default();
                for (j, &z) in a.iter().enumerate() {
                    // Keep the angle well-conditioned even at larger indices.
                    let theta = sign * TAU * ((j * k) % n) as f64 / n as f64;
                    s = s.add(z.mul(C::cis(theta)));
                }
                s
            })
            .collect::<Vec<_>>();
        a = output;
    } else {
        if n > 65536 {
            return Err(err("FFT is limited to 65536 points"));
        }
        if n > 1 {
            let bits = n.trailing_zeros();
            for i in 0..n {
                let j = i.reverse_bits() >> (usize::BITS - bits);
                if j > i {
                    a.swap(i, j);
                }
            }
            let mut len = 2;
            while len <= n {
                for block in a.chunks_exact_mut(len) {
                    for k in 0..len / 2 {
                        let w = C::cis(sign * TAU * k as f64 / len as f64);
                        let left = block[k];
                        let right = w.mul(block[k + len / 2]);
                        block[k] = left.add(right);
                        block[k + len / 2] = left.sub(right);
                    }
                }
                len *= 2;
            }
        }
    }
    if inverse {
        for z in &mut a {
            *z = z.scale(1. / n as f64);
        }
    }
    a.iter().try_for_each(|z| z.checked().map(|_| ()))?;
    Ok(a)
}
fn window(n: usize, kind: usize) -> Vec<C> {
    (0..n)
        .map(|j| {
            let p = if n == 1 {
                1.
            } else {
                let t = TAU * j as f64 / (n - 1) as f64;
                match kind {
                    1 => 0.5 - 0.5 * t.cos(),
                    2 => 0.54 - 0.46 * t.cos(),
                    3 => 0.42 - 0.5 * t.cos() + 0.08 * (2. * t).cos(),
                    _ => 1.,
                }
            };
            C(p, 0.)
        })
        .collect()
}
pub(super) fn call(name: &str, a: &[KalkValue]) -> Result<KalkValue, KalkError> {
    match (name, a) {
        ("fft" | "ifft" | "dft" | "idft", [x]) => result(transform(
            values(x)?,
            name == "ifft" || name == "idft",
            name == "dft" || name == "idft",
        )?),
        ("spectrum", [x]) | ("spectrum", [x, _]) => {
            let mut x = values(x)?;
            if let Some(kind) = a.get(1) {
                let n = x.len();
                for (z, w) in x.iter_mut().zip(window(n, uint(kind, 0, 3)?)) {
                    *z = z.mul(w);
                }
            }
            let n = x.len();
            result(
                transform(x, false, false)?
                    .iter()
                    .map(|z| C(z.abs() / n as f64, 0.)),
            )
        }
        ("window", [n, kind]) => result(window(uint(n, 1, 65536)?, uint(kind, 0, 3)?)),
        ("convolve", [x, y]) => {
            let x = values(x)?;
            let y = values(y)?;
            if x.len().saturating_mul(y.len()) > 1_000_000 {
                return Err(err("Convolution is limited to one million multiply–adds"));
            }
            let mut c = vec![C::default(); x.len() + y.len() - 1];
            for (i, &u) in x.iter().enumerate() {
                for (j, &v) in y.iter().enumerate() {
                    c[i + j] = c[i + j].add(u.mul(v));
                }
            }
            result(c)
        }
        _ => Err(count(
            name,
            if matches!(name, "convolve" | "window") {
                2
            } else {
                1
            },
            a.len(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fft_agrees_with_dft_and_inverts() {
        let x = vec![
            C(2., 0.),
            C(1., -0.5),
            C(4., 0.),
            C(-3., 2.),
            C(0., 0.),
            C(0., 1.),
            C(4., 7.),
            C(-2., 8.),
        ];
        let fast = transform(x.clone(), false, false).unwrap();
        let slow = transform(x.clone(), false, true).unwrap();
        for (a, b) in fast.iter().zip(slow) {
            assert!(a.sub(b).abs() < 1e-10);
        }
        for (a, b) in transform(fast, true, false).unwrap().iter().zip(x) {
            assert!(a.sub(b).abs() < 1e-10);
        }
        assert!(window(5, 1)[0].abs() < 1e-15);
    }
}
