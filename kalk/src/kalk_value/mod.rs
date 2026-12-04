#[cfg(feature = "rug")]
pub mod with_rug;

#[cfg(feature = "rug")]
use rug::{ops::Pow, Float};

#[cfg(not(feature = "rug"))]
pub mod regular;

mod rounding;

use crate::ast::Expr;
use crate::errors::KalkError;
use crate::radix;
use wasm_bindgen::prelude::*;

use self::rounding::EstimationResult;

#[cfg(feature = "rug")]
pub type KalkFloat = rug::Float;

#[cfg(not(feature = "rug"))]
pub type KalkFloat = f64;

#[macro_export]
#[cfg(not(feature = "rug"))]
macro_rules! float {
    ($x:expr) => {{
        $x.clone() as f64
    }};
}

#[macro_export]
#[cfg(feature = "rug")]
macro_rules! float {
    ($x:expr) => {{
        use rug::Float;
        Float::with_val(1024, $x)
    }};
}

#[macro_export]
#[cfg(not(feature = "rug"))]
macro_rules! primitive {
    ($x:expr) => {{
        $x.clone()
    }};
}

#[macro_export]
#[cfg(feature = "rug")]
macro_rules! primitive {
    ($x:expr) => {{
        $x.to_f64()
    }};
}

#[macro_export]
macro_rules! as_number_or_return {
    ($x:expr) => {{
        let value = $x;
        if let KalkValue::Number(real, imaginary, unit) = value {
            (
                real,
                if imaginary == -0f64 {
                    float!(0)
                } else {
                    imaginary
                },
                unit,
            )
        } else {
            return Err(KalkError::UnexpectedType(
                value.get_type_name(),
                vec![String::from("number")],
            ));
        }
    }};
}

#[macro_export]
macro_rules! as_vector_or_return {
    ($x:expr) => {{
        let value = $x;
        if let KalkValue::Vector(values) = value {
            if values.len() == 0 {
                return Err(KalkError::Expected(String::from("a non-empty vector")));
            }

            values
        } else {
            return Err(KalkError::UnexpectedType(
                value.get_type_name(),
                vec![String::from("vector")],
            ));
        }
    }};
}

#[macro_export]
macro_rules! as_number_or_zero {
    ($x:expr) => {{
        use $crate::float;
        if let KalkValue::Number(real, imaginary, unit) = $x {
            (real, imaginary, unit)
        } else {
            (float!(0), float!(0), None)
        }
    }};
}

#[wasm_bindgen]
#[derive(Clone)]
pub struct ScientificNotation {
    pub value: f64,
    pub exponent: i32,
    pub imaginary: bool,
}

#[wasm_bindgen]
#[derive(PartialEq, Eq)]
pub enum ComplexNumberType {
    Real,
    Imaginary,
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum ScientificNotationFormat {
    Normal,
    Engineering,
}

#[wasm_bindgen]
impl ScientificNotation {
    #[wasm_bindgen(js_name = toString)]
    pub fn to_js_string(&self) -> String {
        self.to_string()
    }

    pub fn to_string_format(&self, format: ScientificNotationFormat) -> String {
        match format {
            ScientificNotationFormat::Normal => self.to_string(),
            ScientificNotationFormat::Engineering => self.to_string_eng(),
        }
    }

    fn to_string_eng(&self) -> String {
        let exponent = self.exponent - 1;
        let modulo = exponent.rem_euclid(3);
        let value = self.value * 10_f64.powi(modulo);

        ScientificNotation {
            value,
            exponent: exponent - modulo + 1,
            imaginary: self.imaginary,
        }
        .to_string()
    }
}

impl std::fmt::Display for ScientificNotation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.value == 0.0 {
            return write!(f, "0{}", if self.imaginary { "i" } else { "" });
        }
        if self.value != 1f64 {
            write!(f, "{}×", format_number(self.value))?;
        }
        write!(
            f,
            "10^{}{}",
            self.exponent - 1,
            if self.imaginary { " i" } else { "" }
        )
    }
}

#[derive(PartialEq, Debug, Clone)]
pub enum KalkValue {
    #[cfg(not(feature = "rug"))]
    Number(f64, f64, Option<String>),
    #[cfg(feature = "rug")]
    Number(Float, Float, Option<String>),
    Boolean(bool),
    Vector(Vec<KalkValue>),
    Matrix(Vec<Vec<KalkValue>>),
}

fn complex_text(real: &KalkFloat, imaginary: &KalkFloat, a: String, b: String) -> String {
    if imaginary == &0.0 {
        a
    } else if real == &0.0 {
        b
    } else {
        format!(
            "{a} {} {}",
            if imaginary < &0.0 { "-" } else { "+" },
            b.trim_start_matches('-')
        )
    }
}

fn imaginary_text(value: &KalkFloat, rendered: String) -> String {
    if value == &1.0 {
        "i".into()
    } else if value == &-1.0 {
        "-i".into()
    } else {
        format!("{rendered}i")
    }
}

fn aggregate_element(value: &KalkValue) -> String {
    // Exact fraction notation is useful for cells; do not silently replace
    // values with approximate rounded integers or drop tiny components.
    value
        .estimate()
        .filter(|estimate| estimate.is_exact)
        .map_or_else(
            || value.to_string_with_unit().trim_end().to_owned(),
            |estimate| match value.get_unit() {
                Some(unit) => format!("{} {unit}", estimate.value),
                None => estimate.value,
            },
        )
}

impl std::fmt::Display for KalkValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KalkValue::Number(real, imaginary, _) => {
                let b = imaginary_text(imaginary, format_number_big(imaginary));
                write!(
                    f,
                    "{}",
                    complex_text(real, imaginary, format_number_big(real), b)
                )
            }
            KalkValue::Boolean(value) => write!(f, "{value}"),
            KalkValue::Vector(values) => write!(
                f,
                "({})",
                values
                    .iter()
                    .map(aggregate_element)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            KalkValue::Matrix(rows) => {
                let rows: Vec<Vec<String>> = rows
                    .iter()
                    .map(|row| row.iter().map(aggregate_element).collect())
                    .collect();
                let width = rows
                    .iter()
                    .flatten()
                    .map(|cell| cell.chars().count())
                    .max()
                    .unwrap_or(0);
                write!(f, "[")?;
                for (i, row) in rows.iter().enumerate() {
                    if i != 0 {
                        write!(f, "\n ")?;
                    }
                    for (j, cell) in row.iter().enumerate() {
                        if j + 1 == row.len() {
                            write!(f, "{cell}")?;
                        } else {
                            write!(
                                f,
                                "{cell}, {:padding$}",
                                "",
                                padding = width - cell.chars().count()
                            )?;
                        }
                    }
                }
                write!(f, "]")
            }
        }
    }
}

impl KalkValue {
    pub fn nan() -> Self {
        KalkValue::Number(float!(f64::NAN), float!(0f64), None)
    }

    pub fn get_type_name(&self) -> String {
        match self {
            KalkValue::Number(_, _, _) => String::from("number"),
            KalkValue::Boolean(_) => String::from("boolean"),
            KalkValue::Vector(_) => String::from("vector"),
            KalkValue::Matrix(_) => String::from("matrix"),
        }
    }

    pub fn to_string_big(&self) -> String {
        match self {
            KalkValue::Number(real, imaginary, _) => {
                let b = imaginary_text(imaginary, rounding::trim_zeroes(&imaginary.to_string()));
                complex_text(real, imaginary, rounding::trim_zeroes(&real.to_string()), b)
            }
            KalkValue::Boolean(value) => value.to_string(),
            KalkValue::Vector(values) => format!(
                "({})",
                values
                    .iter()
                    .map(Self::to_string_big)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            KalkValue::Matrix(rows) => format!(
                "[{}]",
                rows.iter()
                    .map(|row| row
                        .iter()
                        .map(Self::to_string_big)
                        .collect::<Vec<_>>()
                        .join(", "))
                    .collect::<Vec<_>>()
                    .join("\n ")
            ),
        }
    }

    pub fn to_string_real(&self, radix: u8) -> String {
        radix::to_radix_pretty_native(&self.to_float(), radix)
    }

    pub fn to_string_imaginary(&self, radix: u8, include_i: bool) -> String {
        let value = self.imaginary_to_float();
        let rendered = radix::to_radix_pretty_native(&value, radix);
        if include_i {
            imaginary_text(&value, rendered)
        } else {
            rendered
        }
    }

    pub fn to_string_pretty_radix(&self, radix: u8, format: ScientificNotationFormat) -> String {
        self.pretty_radix(radix, format, true)
    }

    pub(crate) fn to_string_pretty_radix_numeric(
        &self,
        radix: u8,
        format: ScientificNotationFormat,
    ) -> String {
        self.pretty_radix(radix, format, false)
    }

    fn pretty_radix(
        &self,
        radix: u8,
        format: ScientificNotationFormat,
        include_estimate: bool,
    ) -> String {
        let (real, imaginary, unit) = match self {
            KalkValue::Number(real, imaginary, unit) => (real, imaginary, unit),
            _ => return self.to_string(),
        };

        if real.is_nan() || imaginary.is_nan() {
            return "Not defined.".into();
        }

        let engineering = radix == 10 && matches!(format, ScientificNotationFormat::Engineering);
        let mut has_scientific_notation = false;
        let mut render = |value: &KalkFloat, kind| {
            let is_imaginary = kind == ComplexNumberType::Imaginary;
            if value.is_infinite() {
                let sign = if value.is_sign_negative() { "-" } else { "" };
                return format!("{sign}∞{}", if is_imaginary { "i" } else { "" });
            }
            let scientific = self.to_scientific_notation(kind);
            if radix == 10
                && (engineering || (value != &0.0 && !(-6..8).contains(&scientific.exponent)))
            {
                has_scientific_notation = true;
                return scientific.to_string_format(format);
            }
            let rendered = radix::to_radix_pretty_native(value, radix);
            if is_imaginary {
                imaginary_text(value, rendered)
            } else {
                rendered
            }
        };
        let a = render(real, ComplexNumberType::Real);
        let b = render(imaginary, ComplexNumberType::Imaginary);
        let mut output = complex_text(real, imaginary, a, b);
        if let Some(unit) = unit {
            output.push_str(&format!(" {unit}"));
        }

        if include_estimate && radix == 10 && !engineering && self.is_finite() {
            if let Some(estimate) = self.estimate() {
                if estimate.value != output {
                    let sign = if estimate.is_exact { "=" } else { "≈" };
                    output.push_str(&format!(" {sign} {}", estimate.value));
                }
            } else if has_scientific_notation {
                let ordinary = self.to_string();
                if ordinary != output {
                    output.insert_str(0, &format!("{ordinary} ≈ "));
                }
            }
        }

        output
    }

    pub fn to_string_pretty(&self, format: ScientificNotationFormat) -> String {
        self.to_string_pretty_radix(10, format)
    }

    pub fn to_string_with_unit(&self) -> String {
        match self {
            KalkValue::Number(_, _, unit) => {
                format!("{} {}", self, unit.as_ref().unwrap_or(&String::new()))
            }
            _ => self.to_string(),
        }
    }

    /// Get an estimate of what the number is, eg. 3.141592 => π. Does not work properly with scientific notation.
    pub fn estimate(&self) -> Option<EstimationResult> {
        let rounded_real = rounding::estimate(self, ComplexNumberType::Real);
        let rounded_imaginary = rounding::estimate(self, ComplexNumberType::Imaginary);

        if let (None, None) = (&rounded_real, &rounded_imaginary) {
            return None;
        }

        let mut output = String::new();
        let mut real_is_exact = rounded_real.is_none();
        if let Some(result) = rounded_real {
            real_is_exact = result.is_exact;
            output.push_str(&result.value);
        } else if self.has_real() {
            output.push_str(&self.to_string_real(10));
        }

        let mut imaginary_is_exact = rounded_imaginary.is_none();
        let imaginary_value = if let Some(result) = rounded_imaginary {
            imaginary_is_exact = result.is_exact;

            Some(result.value)
        } else if self.has_imaginary() {
            Some(self.to_string_imaginary(10, false))
        } else {
            None
        };

        let is_exact = real_is_exact && imaginary_is_exact;
        if let Some(value) = imaginary_value {
            // Clear output if it's just 0.
            if output == "0" {
                output = String::new();
            }

            if value == "0" {
                // If both values ended up being estimated as zero,
                // return zero.
                if output.is_empty() {
                    return Some(EstimationResult {
                        value: String::from("0"),
                        is_exact,
                    });
                }
            } else {
                let sign = if value.starts_with('-') { "-" } else { "+" };
                let value = match value.as_ref() {
                    "1" => String::from("i"),
                    "-1" => String::from("-i"),
                    _ => format!("{}i", value),
                };

                // If there is a real value as well
                if !output.is_empty() {
                    output.push_str(&format!(" {} {}", sign, value.trim_start_matches('-')));
                } else {
                    output.push_str(&value);
                }
            }
        }

        Some(EstimationResult {
            value: output,
            is_exact,
        })
    }

    /// Basic up/down rounding from 0.00xxx or 0.999xxx or xx.000xxx, etc.
    pub fn round(&self) -> Option<KalkValue> {
        let rounded_real = rounding::round(self, ComplexNumberType::Real);
        let rounded_imaginary = rounding::round(self, ComplexNumberType::Imaginary);

        if let (None, None) = (&rounded_real, &rounded_imaginary) {
            return None;
        }

        let (original_real, original_imaginary, unit) = match self {
            KalkValue::Number(real, imaginary, unit) => (real, imaginary, unit),
            _ => return None,
        };

        Some(KalkValue::Number(
            if let Some(KalkValue::Number(real, _, _)) = rounded_real {
                real
            } else {
                original_real.clone()
            },
            if let Some(KalkValue::Number(_, imaginary, _)) = rounded_imaginary {
                imaginary
            } else {
                original_imaginary.clone()
            },
            unit.clone(),
        ))
    }

    pub fn round_if_needed(self) -> KalkValue {
        if let Some(rounded) = self.round() {
            rounded
        } else {
            self
        }
    }

    pub fn has_real(&self) -> bool {
        if let KalkValue::Number(real, _, _) = self {
            real != &0f64
        } else {
            false
        }
    }

    pub fn has_imaginary(&self) -> bool {
        if let KalkValue::Number(_, imaginary, _) = self {
            imaginary != &0f64 && imaginary != &-0f64
        } else {
            false
        }
    }

    pub fn is_nan(&self) -> bool {
        if let KalkValue::Number(real, imaginary, _) = self {
            real.is_nan() || imaginary.is_nan()
        } else {
            false
        }
    }

    pub fn is_finite(&self) -> bool {
        //#[cfg(feature = "rug")]
        if let KalkValue::Number(real, imaginary, _) = self {
            real.is_finite() && imaginary.is_finite()
        } else {
            false
        }
        //#[cfg(not(feature = "rug"))]
        //if let KalkValue::Number(real, imaginary, _) = self {
        //    real.is_finite() && imaginary.is_finite()
        //} else {
        //    false
        //}
    }

    pub fn to_scientific_notation(
        &self,
        complex_number_type: ComplexNumberType,
    ) -> ScientificNotation {
        let imaginary = complex_number_type == ComplexNumberType::Imaginary;
        let value = if imaginary {
            self.imaginary_to_float()
        } else {
            self.to_float()
        };
        scientific_parts(&value, imaginary)
    }

    pub fn has_unit(&self) -> bool {
        if let KalkValue::Number(_, _, unit) = self {
            unit.is_some()
        } else {
            false
        }
    }

    pub fn get_unit(&self) -> Option<&String> {
        if let KalkValue::Number(_, _, unit) = self {
            unit.as_ref()
        } else {
            None
        }
    }

    pub(crate) fn convert_to_unit(
        &self,
        context: &mut crate::interpreter::Context,
        to_unit: &str,
    ) -> Option<KalkValue> {
        if let KalkValue::Number(real, imaginary, unit) = self {
            if unit.as_deref() == Some(to_unit) {
                return Some(self.clone());
            }
            let result = crate::interpreter::convert_unit(
                context,
                &Expr::Preevaluated(KalkValue::Number(real.clone(), imaginary.clone(), None)),
                unit.as_ref(),
                Some(&to_unit.to_string()),
            );

            result.ok()
        } else {
            None
        }
    }

    pub(crate) fn add(
        self,
        context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        let right = additive_rhs(context, &self, rhs)?;
        self.add_without_unit(&right)
    }

    pub(crate) fn sub(
        self,
        context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        let right = additive_rhs(context, &self, rhs)?;
        self.sub_without_unit(&right)
    }

    pub(crate) fn mul(
        self,
        _context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        self.mul_without_unit(&rhs)
    }

    pub(crate) fn div(
        self,
        _context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        self.div_without_unit(&rhs)
    }

    fn shift(op: &str, lhs: &KalkValue, rhs: KalkValue) -> Result<KalkValue, KalkError> {
        if lhs.has_imaginary() || rhs.has_imaginary() {
            return Err(KalkError::CannotShiftByImaginary);
        }

        if let KalkValue::Number(_, _, _) = lhs {
            if let KalkValue::Number(right_real, i, s) = rhs {
                return Ok(KalkValue::Number(pow(float!(2), right_real), i, s));
            }
        }

        Err(KalkError::IncompatibleTypesForOperation(
            String::from(op),
            lhs.get_type_name(),
            rhs.get_type_name(),
        ))
    }

    pub(crate) fn shl(
        self,
        context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        let power = Self::shift("left shift", &self, rhs)?;
        self.mul(context, power)
    }

    pub(crate) fn shr(
        self,
        context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        let power = Self::shift("right shift", &self, rhs)?;
        self.div(context, power)
    }

    pub(crate) fn pow(
        self,
        _context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        self.pow_without_unit(&rhs)
    }

    pub(crate) fn rem(
        self,
        context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        Ok(if let KalkValue::Number(real, _, unit) = &self {
            let right = additive_rhs(context, &self, rhs)?;
            if let KalkValue::Number(right_real, _, right_unit) = right {
                KalkValue::Number(
                    real % right_real,
                    float!(0f64),
                    right_unit.or_else(|| unit.clone()),
                )
            } else {
                self
            }
        } else {
            self
        })
    }

    pub(crate) fn eq(
        self,
        context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        let right = additive_rhs(context, &self, rhs)?;
        self.eq_without_unit(&right)
    }

    pub(crate) fn not_eq(
        self,
        context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        let right = additive_rhs(context, &self, rhs)?;
        self.not_eq_without_unit(&right)
    }

    pub(crate) fn greater_than(
        self,
        context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        let right = additive_rhs(context, &self, rhs)?;
        self.greater_than_without_unit(&right)
    }

    pub(crate) fn less_than(
        self,
        context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        let right = additive_rhs(context, &self, rhs)?;
        self.less_than_without_unit(&right)
    }

    pub(crate) fn greater_or_equals(
        self,
        context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        let right = additive_rhs(context, &self, rhs)?;
        if let (KalkValue::Boolean(greater), KalkValue::Boolean(equal)) = (
            self.greater_than_without_unit(&right)?,
            self.eq_without_unit(&right)?,
        ) {
            Ok(KalkValue::Boolean(greater || equal))
        } else {
            unreachable!()
        }
    }

    pub(crate) fn less_or_equals(
        self,
        context: &mut crate::interpreter::Context,
        rhs: KalkValue,
    ) -> Result<KalkValue, KalkError> {
        let right = additive_rhs(context, &self, rhs)?;
        if let (KalkValue::Boolean(less), KalkValue::Boolean(equal)) = (
            self.less_than_without_unit(&right)?,
            self.eq_without_unit(&right)?,
        ) {
            Ok(KalkValue::Boolean(less || equal))
        } else {
            unreachable!()
        }
    }

    pub(crate) fn and(self, rhs: &KalkValue) -> Result<KalkValue, KalkError> {
        match (self, rhs) {
            (KalkValue::Boolean(boolean), KalkValue::Boolean(boolean_rhs)) => {
                Ok(KalkValue::Boolean(boolean && *boolean_rhs))
            }
            (lhs, rhs) => Err(KalkError::IncompatibleTypesForOperation(
                String::from("and"),
                lhs.get_type_name(),
                rhs.get_type_name(),
            )),
        }
    }

    pub(crate) fn or(self, rhs: &KalkValue) -> Result<KalkValue, KalkError> {
        match (self, rhs) {
            (KalkValue::Boolean(boolean), KalkValue::Boolean(boolean_rhs)) => {
                Ok(KalkValue::Boolean(boolean || *boolean_rhs))
            }
            (lhs, rhs) => Err(KalkError::IncompatibleTypesForOperation(
                String::from("or"),
                lhs.get_type_name(),
                rhs.get_type_name(),
            )),
        }
    }

    pub(crate) fn add_without_unit(self, rhs: &KalkValue) -> Result<KalkValue, KalkError> {
        match (self.clone(), rhs) {
            (
                KalkValue::Number(real, imaginary, left_unit),
                KalkValue::Number(real_rhs, imaginary_rhs, unit),
            ) => Ok(KalkValue::Number(
                real + real_rhs,
                imaginary + imaginary_rhs,
                additive_unit(left_unit.as_ref(), unit.as_ref())?,
            )),
            (KalkValue::Matrix(_), _) | (_, KalkValue::Matrix(_)) => {
                calculate_matrix(self, rhs, &KalkValue::add_without_unit)
            }
            (KalkValue::Vector(_), _) | (_, KalkValue::Vector(_)) => {
                calculate_vector(self, rhs, &KalkValue::add_without_unit)
            }
            _ => Err(KalkError::IncompatibleTypesForOperation(
                String::from("addition"),
                self.get_type_name(),
                rhs.get_type_name(),
            )),
        }
    }

    pub(crate) fn sub_without_unit(self, rhs: &KalkValue) -> Result<KalkValue, KalkError> {
        match (self.clone(), rhs) {
            (
                KalkValue::Number(real, imaginary, left_unit),
                KalkValue::Number(real_rhs, imaginary_rhs, unit),
            ) => Ok(KalkValue::Number(
                real - real_rhs,
                imaginary - imaginary_rhs,
                additive_unit(left_unit.as_ref(), unit.as_ref())?,
            )),
            (KalkValue::Matrix(_), _) | (_, KalkValue::Matrix(_)) => {
                calculate_matrix(self, rhs, &KalkValue::sub_without_unit)
            }
            (KalkValue::Vector(_), _) | (_, KalkValue::Vector(_)) => {
                calculate_vector(self, rhs, &KalkValue::sub_without_unit)
            }
            _ => Err(KalkError::IncompatibleTypesForOperation(
                String::from("subtraction"),
                self.get_type_name(),
                rhs.get_type_name(),
            )),
        }
    }

    pub(crate) fn mul_without_unit(self, rhs: &KalkValue) -> Result<KalkValue, KalkError> {
        let lhs = &self;
        match (lhs, rhs) {
            (
                KalkValue::Number(real, imaginary, left_unit),
                KalkValue::Number(real_rhs, imaginary_rhs, unit),
            ) => Ok(KalkValue::Number(
                // (a + bi)(c + di) = ac + adi + bci + bdi²
                real.clone() * real_rhs - imaginary.clone() * imaginary_rhs,
                real.clone() * imaginary_rhs + imaginary * real_rhs,
                combine_units(left_unit.as_deref(), unit.as_deref(), 1)?,
            )),
            (KalkValue::Matrix(_), KalkValue::Number(_, _, _))
            | (KalkValue::Number(_, _, _), KalkValue::Matrix(_)) => {
                calculate_matrix(lhs.clone(), rhs, &KalkValue::mul_without_unit)
            }
            (KalkValue::Matrix(rows), KalkValue::Vector(values_rhs)) => {
                if matrix_columns(rows)? != values_rhs.len() {
                    return Err(KalkError::IncompatibleVectorsMatrixes);
                }

                let mut new_values: Vec<KalkValue> = Vec::new();
                for row in rows {
                    let mut sum = KalkValue::from(0);
                    for (x, y) in row.iter().zip(values_rhs) {
                        sum = sum
                            .clone()
                            .add_without_unit(&x.clone().mul_without_unit(y)?)?;
                    }

                    new_values.push(sum);
                }

                Ok(KalkValue::Vector(new_values))
            }
            (KalkValue::Matrix(rows), KalkValue::Matrix(rows_rhs)) => {
                let lhs_columns = matrix_columns(rows)?;
                if lhs_columns != rows_rhs.len() {
                    return Err(KalkError::IncompatibleVectorsMatrixes);
                }

                let rhs_columns = matrix_columns(rows_rhs)?;
                let mut result = vec![vec![KalkValue::from(0f64); rhs_columns]; rows.len()];

                // For every row in lhs
                for i in 0..rows.len() {
                    // For every column in rhs
                    for j in 0..rhs_columns {
                        let mut sum = KalkValue::from(0f64);

                        // For every value in the current lhs row
                        for (k, value) in rows[i].iter().enumerate() {
                            let value_rhs = &rows_rhs[k][j];
                            sum =
                                sum.add_without_unit(&value.clone().mul_without_unit(value_rhs)?)?;
                        }

                        result[i][j] = sum;
                    }
                }

                Ok(KalkValue::Matrix(result))
            }
            (KalkValue::Vector(values), KalkValue::Matrix(rows)) => {
                let columns = matrix_columns(rows)?;
                if values.len() != rows.len() {
                    return Err(KalkError::IncompatibleVectorsMatrixes);
                }
                (0..columns)
                    .map(|column| {
                        values
                            .iter()
                            .zip(rows)
                            .try_fold(KalkValue::from(0), |sum, (value, row)| {
                                sum.add_without_unit(&value.clone().mul_without_unit(&row[column])?)
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map(KalkValue::Vector)
            }
            (KalkValue::Vector(_), KalkValue::Number(_, _, _))
            | (KalkValue::Number(_, _, _), KalkValue::Vector(_)) => {
                calculate_vector(self, rhs, &KalkValue::mul_without_unit)
            }
            (KalkValue::Vector(values), KalkValue::Vector(values_rhs)) => {
                if values.len() != values_rhs.len() {
                    return Err(KalkError::IncompatibleVectorsMatrixes);
                }

                let mut sum = KalkValue::from(0f64);
                for (value, value_rhs) in values.iter().zip(values_rhs) {
                    sum = sum.add_without_unit(&value.clone().mul_without_unit(value_rhs)?)?;
                }

                Ok(sum)
            }
            _ => Err(KalkError::IncompatibleTypesForOperation(
                String::from("multiplication"),
                self.get_type_name(),
                rhs.get_type_name(),
            )),
        }
    }

    pub(crate) fn div_without_unit(self, rhs: &KalkValue) -> Result<KalkValue, KalkError> {
        match (self.clone(), rhs.clone()) {
            (KalkValue::Number(real, imaginary, left_unit), KalkValue::Number(c, d, unit)) => {
                let unit = combine_units(left_unit.as_deref(), unit.as_deref(), -1)?;
                if d == 0.0 {
                    return Ok(KalkValue::Number(
                        real / c.clone(),
                        if imaginary == 0.0 {
                            imaginary
                        } else {
                            imaginary / c
                        },
                        unit,
                    ));
                }
                if c == 0.0 {
                    return Ok(KalkValue::Number(imaginary / &d, -(real / d), unit));
                }
                // Normalize the divisor to avoid squaring huge or tiny inputs.
                let c_abs = c.clone().abs();
                let d_abs = d.clone().abs();
                let scale = if c_abs >= d_abs { c_abs } else { d_abs };
                let c = c / scale.clone();
                let d = d / scale.clone();
                let denominator = c.clone() * &c + d.clone() * &d;
                let b_abs = imaginary.clone().abs();
                let a_abs = real.clone().abs();
                let numerator_scale = if a_abs >= b_abs { a_abs } else { b_abs };
                if numerator_scale == 0.0 && scale.is_finite() {
                    return Ok(KalkValue::Number(real, imaginary, unit));
                }
                let c = c / denominator.clone();
                let d = d / denominator;
                let direct_real = real.clone() * &c + imaginary.clone() * &d;
                let direct_imaginary = imaginary.clone() * &c - real.clone() * &d;
                // Prefer the unscaled numerator when it fits: normalizing it
                // can erase a tiny component next to a much larger one.
                if direct_real.is_finite()
                    && direct_imaginary.is_finite()
                    && (numerator_scale >= f64::MIN_POSITIVE || scale >= 1.0)
                {
                    return Ok(KalkValue::Number(
                        direct_real / &scale,
                        direct_imaginary / scale,
                        unit,
                    ));
                }
                let a = real / numerator_scale.clone();
                let b = imaginary / numerator_scale.clone();
                let ratio = numerator_scale.clone() / scale.clone();
                let rescale = |component: KalkFloat| {
                    if ratio.is_infinite() {
                        component * numerator_scale.clone() / scale.clone()
                    } else {
                        component * &ratio
                    }
                };
                Ok(KalkValue::Number(
                    rescale(a.clone() * &c + b.clone() * &d),
                    rescale(b * c - a * d),
                    unit,
                ))
            }
            (KalkValue::Matrix(_), _) | (_, KalkValue::Matrix(_)) => {
                calculate_matrix(self, rhs, &KalkValue::div_without_unit)
            }
            (KalkValue::Vector(_), _) | (_, KalkValue::Vector(_)) => {
                calculate_vector(self, rhs, &KalkValue::div_without_unit)
            }
            _ => Err(KalkError::IncompatibleTypesForOperation(
                String::from("division"),
                self.get_type_name(),
                rhs.get_type_name(),
            )),
        }
    }

    pub(crate) fn pow_without_unit(self, rhs: &KalkValue) -> Result<KalkValue, KalkError> {
        match (self.clone(), rhs) {
            (
                KalkValue::Number(real, imaginary, left_unit),
                KalkValue::Number(real_rhs, imaginary_rhs, unit),
            ) => {
                let integer = real_rhs.is_finite() && real_rhs.clone().fract() == 0.0;
                if unit.is_some() {
                    return Err(KalkError::InvalidUnit);
                }
                let unit = match left_unit.as_deref() {
                    Some(_)
                        if !integer
                            || imaginary_rhs != &0.0
                            || real_rhs.clone().abs() > i32::MAX as f64 =>
                    {
                        return Err(KalkError::InvalidUnit)
                    }
                    Some(label) => combine_units(None, Some(label), primitive!(real_rhs) as i32)?,
                    None => None,
                };
                if imaginary_rhs == &0.0 && real_rhs == &0.0 {
                    return Ok(KalkValue::Number(float!(1), float!(0), unit.clone()));
                }
                if real == 0.0 && imaginary == 0.0 && imaginary_rhs != &0.0 {
                    return Ok(Self::nan());
                }
                if self.has_imaginary()
                    && imaginary_rhs == &0.0
                    && integer
                    && real_rhs.clone().abs() <= u32::MAX as f64
                {
                    let mut exponent = primitive!(real_rhs).abs() as u32;
                    let mut base = if real_rhs < &0.0 {
                        KalkValue::from(1).div_without_unit(&KalkValue::Number(
                            real.clone(),
                            imaginary.clone(),
                            None,
                        ))?
                    } else {
                        KalkValue::Number(real.clone(), imaginary.clone(), None)
                    };
                    let mut result = KalkValue::from(1);
                    while exponent > 0 {
                        if exponent & 1 == 1 {
                            result = result.mul_without_unit(&base)?;
                        }
                        exponent >>= 1;
                        if exponent != 0 {
                            base = base.clone().mul_without_unit(&base)?;
                        }
                    }
                    let (real, imaginary) = result.values();
                    return Ok(KalkValue::Number(real, imaginary, unit.clone()));
                }
                if real < 0.0
                    && real.is_finite()
                    && imaginary == 0.0
                    && imaginary_rhs == &0.0
                    && !integer
                {
                    // Odd half-integer powers of a negative real lie exactly
                    // on the imaginary axis; don't manufacture a cosine residue.
                    let quadrant = real_rhs.clone() % 2.0f64;
                    if quadrant == 0.5 || quadrant == -1.5 || quadrant == -0.5 || quadrant == 1.5 {
                        let magnitude = pow(-real, real_rhs.clone());
                        let component = if quadrant == 0.5 || quadrant == -1.5 {
                            magnitude
                        } else {
                            -magnitude
                        };
                        return Ok(KalkValue::Number(float!(0), component, unit));
                    }
                }
                if self.has_imaginary() || imaginary_rhs != &0.0 || (real < 0.0 && !integer) {
                    let arg = crate::prelude::funcs::arg(self)?.values().0;
                    let a = real.abs();
                    let b = imaginary.abs();
                    let (larger, smaller) = if a >= b { (a, b) } else { (b, a) };
                    let ratio = smaller / larger.clone();
                    let log_abs = larger.ln() + (ratio.clone() * ratio + 1.0f64).ln() * 0.5f64;
                    let c = real_rhs;
                    let d = imaginary_rhs;
                    let modulus = (c.clone() * &log_abs - d.clone() * &arg).exp();
                    let angle = c.clone() * arg + d.clone() * log_abs;
                    Ok(KalkValue::Number(
                        angle.clone().cos() * &modulus,
                        angle.sin() * modulus,
                        unit.clone(),
                    ))
                } else {
                    Ok(KalkValue::Number(
                        pow(real, real_rhs.clone()),
                        float!(0),
                        unit.clone(),
                    ))
                }
            }
            (KalkValue::Matrix(rows), KalkValue::Number(real, imaginary, unit)) => {
                if imaginary != &0.0 {
                    return Err(KalkError::ExpectedReal);
                }
                if unit.is_some()
                    || !real.is_finite()
                    || real < &0.0
                    || real.clone().fract() != 0.0
                    || real > &(u32::MAX as f64)
                {
                    return Err(KalkError::Expected(
                        "a unitless integer exponent from 0 to 4294967295".into(),
                    ));
                }
                let n = matrix_columns(&rows)?;
                if rows.len() != n {
                    return Err(KalkError::Expected("a square matrix".into()));
                }
                let mut exponent = primitive!(real) as u32;
                let mut base = self;
                let mut result = KalkValue::Matrix(
                    (0..n)
                        .map(|i| (0..n).map(|j| KalkValue::from(i32::from(i == j))).collect())
                        .collect(),
                );
                while exponent > 0 {
                    if exponent & 1 == 1 {
                        result = result.mul_without_unit(&base)?;
                    }
                    exponent >>= 1;
                    if exponent != 0 {
                        base = base.clone().mul_without_unit(&base)?;
                    }
                }
                Ok(result)
            }
            (KalkValue::Number(_, _, _), KalkValue::Matrix(_)) => {
                calculate_matrix(self, rhs, &KalkValue::pow_without_unit)
            }
            (KalkValue::Vector(_), _) | (_, KalkValue::Vector(_)) => {
                calculate_vector(self, rhs, &KalkValue::pow_without_unit)
            }
            _ => Err(KalkError::IncompatibleTypesForOperation(
                String::from("pow"),
                self.get_type_name(),
                rhs.get_type_name(),
            )),
        }
    }

    pub(crate) fn eq_without_unit(&self, rhs: &KalkValue) -> Result<KalkValue, KalkError> {
        match (self, rhs) {
            (
                KalkValue::Number(real, imaginary, _),
                KalkValue::Number(real_rhs, imaginary_rhs, _),
            ) => Ok(KalkValue::Boolean(
                real == real_rhs && imaginary == imaginary_rhs,
            )),
            (KalkValue::Boolean(boolean), KalkValue::Boolean(boolean_rhs)) => {
                Ok(KalkValue::Boolean(boolean == boolean_rhs))
            }
            (KalkValue::Matrix(rows), KalkValue::Matrix(rows_rhs)) => {
                if rows.len() != rows_rhs.len()
                    || rows.iter().zip(rows_rhs).any(|(a, b)| a.len() != b.len())
                {
                    return Ok(KalkValue::Boolean(false));
                }
                let mut matrices_are_equal = true;
                for (row, row_rhs) in rows.iter().zip(rows_rhs) {
                    for (value, value_rhs) in row.iter().zip(row_rhs) {
                        if let KalkValue::Boolean(are_equal) = value.eq_without_unit(value_rhs)? {
                            if !are_equal {
                                matrices_are_equal = false;
                            }
                        }
                    }
                }

                Ok(KalkValue::Boolean(matrices_are_equal))
            }

            (KalkValue::Vector(values), KalkValue::Vector(values_rhs)) => {
                if values.len() != values_rhs.len() {
                    return Ok(KalkValue::Boolean(false));
                }
                let mut vecs_are_equal = true;
                for (value, value_rhs) in values.iter().zip(values_rhs) {
                    if let KalkValue::Boolean(are_equal) = value.eq_without_unit(value_rhs)? {
                        if !are_equal {
                            vecs_are_equal = false;
                        }
                    }
                }

                Ok(KalkValue::Boolean(vecs_are_equal))
            }
            _ => Err(KalkError::IncompatibleTypesForOperation(
                String::from("equal"),
                self.get_type_name(),
                rhs.get_type_name(),
            )),
        }
    }

    pub(crate) fn not_eq_without_unit(&self, rhs: &KalkValue) -> Result<KalkValue, KalkError> {
        match self.eq_without_unit(rhs)? {
            KalkValue::Boolean(equal) => Ok(KalkValue::Boolean(!equal)),
            _ => unreachable!(),
        }
    }

    pub(crate) fn greater_than_without_unit(
        &self,
        rhs: &KalkValue,
    ) -> Result<KalkValue, KalkError> {
        if self.has_imaginary() || rhs.has_imaginary() {
            return Err(KalkError::ExpectedReal);
        }

        match (self, rhs) {
            (KalkValue::Number(real, _, _), KalkValue::Number(real_rhs, _, _)) => {
                Ok(KalkValue::Boolean(real > real_rhs))
            }
            _ => Err(KalkError::IncompatibleTypesForOperation(
                String::from("greater than"),
                self.get_type_name(),
                rhs.get_type_name(),
            )),
        }
    }

    pub(crate) fn less_than_without_unit(&self, rhs: &KalkValue) -> Result<KalkValue, KalkError> {
        if self.has_imaginary() || rhs.has_imaginary() {
            return Err(KalkError::ExpectedReal);
        }

        match (self, rhs) {
            (KalkValue::Number(real, _, _), KalkValue::Number(real_rhs, _, _)) => {
                Ok(KalkValue::Boolean(real < real_rhs))
            }
            _ => Err(KalkError::IncompatibleTypesForOperation(
                String::from("less than"),
                self.get_type_name(),
                rhs.get_type_name(),
            )),
        }
    }

    pub fn get_conjugate(&self) -> Result<KalkValue, KalkError> {
        match self {
            KalkValue::Number(real, imaginary, unit) => Ok(KalkValue::Number(
                real.clone(),
                imaginary.clone() * (-1f64),
                unit.clone(),
            )),
            _ => Err(KalkError::UnexpectedType(
                self.get_type_name(),
                vec![String::from("number")],
            )),
        }
    }
}

pub fn format_number(input: f64) -> String {
    let rounded = format!("{:.1$}", input, 10);
    let result = if rounded.contains('.') {
        rounded
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    } else {
        rounded
    };

    spaced(&result)
}

#[cfg(feature = "rug")]
fn scientific_parts(value: &KalkFloat, imaginary: bool) -> ScientificNotation {
    let (negative, digits, exponent) = value.to_sign_string_exp(10, Some(12));
    match exponent {
        Some(exponent) => {
            let mantissa = format!("{}.{}", &digits[..1], &digits[1..])
                .parse::<f64>()
                .unwrap_or(0.0);
            ScientificNotation {
                value: if negative { -mantissa } else { mantissa },
                exponent,
                imaginary,
            }
        }
        None => ScientificNotation {
            value: 0.0,
            exponent: 0,
            imaginary,
        },
    }
}

#[cfg(not(feature = "rug"))]
fn scientific_parts(value: &KalkFloat, imaginary: bool) -> ScientificNotation {
    let text = format!("{value:e}");
    let (value, exponent) = text
        .split_once('e')
        .map_or((0.0, 0), |(mantissa, exponent)| {
            (
                mantissa.parse().unwrap_or(0.0),
                exponent.parse::<i32>().unwrap_or(0) + 1,
            )
        });
    ScientificNotation {
        value,
        exponent,
        imaginary,
    }
}

#[cfg(feature = "rug")]
pub fn format_number_big(input: &Float) -> String {
    if input == &0.0 {
        return "0".into();
    }
    if !input.is_finite() {
        return input.to_string();
    }
    let sci = scientific_parts(input, false);
    if (-8..15).contains(&sci.exponent) {
        return format_number(input.to_f64());
    }
    if (15..=40).contains(&sci.exponent) && input.is_integer() {
        return spaced(&input.to_integer().unwrap().to_string());
    }
    sci.to_string()
}

#[cfg(not(feature = "rug"))]
pub fn format_number_big(input: &f64) -> String {
    if *input == 0.0 {
        return "0".into();
    }
    if input.is_finite() && (input.abs() < 1e-10 || input.abs() >= 1e40) {
        scientific_parts(input, false).to_string()
    } else {
        format_number(*input)
    }
}

fn calculate_vector(
    x: KalkValue,
    y: &KalkValue,
    action: &dyn Fn(KalkValue, &KalkValue) -> Result<KalkValue, KalkError>,
) -> Result<KalkValue, KalkError> {
    match (x, y) {
        (KalkValue::Vector(values), KalkValue::Number(_, _, _)) => {
            let mut new_values = Vec::new();
            for value in values {
                new_values.push(action(value.clone(), y)?);
            }

            Ok(KalkValue::Vector(new_values))
        }
        (scalar @ KalkValue::Number(_, _, _), KalkValue::Vector(values_rhs)) => {
            let mut new_values = Vec::new();
            for value in values_rhs {
                new_values.push(action(scalar.clone(), value)?);
            }

            Ok(KalkValue::Vector(new_values))
        }
        (KalkValue::Vector(values), KalkValue::Vector(values_rhs)) => {
            if values.len() != values_rhs.len() {
                return Err(KalkError::IncompatibleVectorsMatrixes);
            }

            let mut new_values = Vec::new();
            for (value, value_rhs) in values.iter().zip(values_rhs) {
                new_values.push(action(value.clone(), value_rhs)?);
            }

            Ok(KalkValue::Vector(new_values))
        }
        (x, y) => Err(KalkError::IncompatibleTypesForOperation(
            String::from("vector operation"),
            x.get_type_name(),
            y.get_type_name(),
        )),
    }
}

fn matrix_columns(rows: &[Vec<KalkValue>]) -> Result<usize, KalkError> {
    let columns = rows.first().map_or(0, Vec::len);
    if columns == 0 || rows.iter().any(|row| row.len() != columns) {
        return Err(KalkError::Expected("a non-empty rectangular matrix".into()));
    }
    Ok(columns)
}

fn calculate_matrix(
    x: KalkValue,
    y: &KalkValue,
    action: &dyn Fn(KalkValue, &KalkValue) -> Result<KalkValue, KalkError>,
) -> Result<KalkValue, KalkError> {
    let apply = |left: &KalkValue, right: &KalkValue, reverse: bool| {
        if reverse {
            action(right.clone(), left)
        } else {
            action(left.clone(), right)
        }
    };
    let (matrix, other, reverse) = match (&x, y) {
        (KalkValue::Matrix(rows), other) => (rows, other, false),
        (other, KalkValue::Matrix(rows)) => (rows, other, true),
        _ => return Err(KalkError::IncompatibleVectorsMatrixes),
    };
    let columns = matrix_columns(matrix)?;
    let result: Result<Vec<Vec<KalkValue>>, KalkError> = match other {
        KalkValue::Number(_, _, _) => matrix
            .iter()
            .map(|row| {
                row.iter()
                    .map(|value| apply(value, other, reverse))
                    .collect()
            })
            .collect(),
        KalkValue::Vector(values) if matrix.len() == values.len() => matrix
            .iter()
            .zip(values)
            .map(|(row, other)| {
                row.iter()
                    .map(|value| apply(value, other, reverse))
                    .collect()
            })
            .collect(),
        KalkValue::Matrix(rows)
            if matrix.len() == rows.len() && columns == matrix_columns(rows)? =>
        {
            matrix
                .iter()
                .zip(rows)
                .map(|(row, other)| {
                    row.iter()
                        .zip(other)
                        .map(|(left, right)| apply(left, right, false))
                        .collect()
                })
                .collect()
        }
        _ => return Err(KalkError::IncompatibleVectorsMatrixes),
    };
    result.map(KalkValue::Matrix)
}

fn spaced(number_str: &str) -> String {
    let dot_pos = number_str.find('.');
    let integer_boundary = if let Some(dot_pos) = dot_pos {
        dot_pos
    } else {
        number_str.len()
    };

    if integer_boundary < 5 {
        return number_str.into();
    }

    let bytes = number_str.as_bytes();
    let mut at_decimals = dot_pos.is_some();
    let mut i = number_str.len() - 1;
    let mut c = 0;
    let mut new_str = String::new();
    while i > 0 {
        if bytes[i] as char == '.' {
            new_str.push('.');
            at_decimals = false;
            i -= 1;
            c = 0;
            continue;
        }

        if !at_decimals && c == 3 {
            new_str.push(' ');
            c = 0;
        }

        new_str.push(bytes[i] as char);
        c += 1;
        i -= 1;
    }

    if c == 3 {
        new_str.push(' ');
    }
    new_str.push(bytes[0] as char);

    new_str.chars().rev().collect::<String>()
}

fn additive_unit(
    left: Option<&String>,
    right: Option<&String>,
) -> Result<Option<String>, KalkError> {
    match (left, right) {
        (Some(a), Some(b)) if a != b => Err(KalkError::InvalidUnit),
        _ => Ok(left.or(right).cloned()),
    }
}

fn additive_rhs(
    context: &mut crate::interpreter::Context,
    left: &KalkValue,
    right: KalkValue,
) -> Result<KalkValue, KalkError> {
    match (left.get_unit(), right.get_unit()) {
        (Some(a), Some(b)) if a != b => right
            .convert_to_unit(context, a)
            .ok_or(KalkError::InvalidUnit),
        (Some(a), None) if crate::dimensions::native_label(a) && nonzero_scalar(&right) => {
            Err(KalkError::InvalidUnit)
        }
        (None, Some(b)) if crate::dimensions::native_label(b) && nonzero_scalar(left) => {
            Err(KalkError::InvalidUnit)
        }
        _ => Ok(right),
    }
}

fn nonzero_scalar(value: &KalkValue) -> bool {
    matches!(value, KalkValue::Number(re, im, None) if *re != 0.0 || *im != 0.0)
}

// Unit declarations use atomic identifiers. Composite display units generated
// here contain '*' and signed integer '^' exponents, so chained arithmetic
// can merge them without conflating unlike dimensions.
fn combine_units(
    left: Option<&str>,
    right: Option<&str>,
    right_power: i32,
) -> Result<Option<String>, KalkError> {
    let mut powers = std::collections::BTreeMap::<&str, i32>::new();
    for (unit, multiplier) in [(left, 1), (right, right_power)] {
        for term in unit.into_iter().flat_map(|u| u.split('*')) {
            let (name, exponent) = match term.rsplit_once('^') {
                Some((name, exponent)) => (
                    name,
                    exponent
                        .parse::<i32>()
                        .map_err(|_| KalkError::InvalidUnit)?,
                ),
                None => (term, 1),
            };
            let current = powers.entry(name).or_default();
            *current = current
                .checked_add(
                    exponent
                        .checked_mul(multiplier)
                        .ok_or(KalkError::InvalidUnit)?,
                )
                .ok_or(KalkError::InvalidUnit)?;
        }
    }
    let display = powers
        .into_iter()
        .filter_map(|(name, exponent)| match exponent {
            0 => None,
            1 => Some(name.to_string()),
            _ => Some(format!("{name}^{exponent}")),
        })
        .collect::<Vec<_>>()
        .join("*");
    Ok(if display.is_empty() {
        None
    } else {
        Some(display)
    })
}

#[cfg(not(feature = "rug"))]
fn pow(x: f64, y: f64) -> f64 {
    x.powf(y)
}

#[cfg(feature = "rug")]
fn pow(x: Float, y: Float) -> Float {
    x.pow(y)
}

impl From<ScientificNotation> for String {
    fn from(val: ScientificNotation) -> Self {
        val.to_string()
    }
}

/*impl std::iter::Sum<KalkValue> for KalkValue {
    fn sum<I>(iter: I) -> KalkValue
    where
        I: std::iter::Iterator<Item = KalkValue>,
    {
        let mut sum = KalkValue::from(0f64);
        for x in iter {
            sum = sum.add_without_unit(&x);
        }

        sum
    }
}*/

impl From<KalkValue> for String {
    fn from(val: KalkValue) -> Self {
        val.to_string()
    }
}

impl From<KalkValue> for f64 {
    fn from(val: KalkValue) -> Self {
        val.to_f64()
    }
}

impl From<f64> for KalkValue {
    fn from(x: f64) -> Self {
        KalkValue::Number(float!(x), float!(0), None)
    }
}

impl From<f32> for KalkValue {
    fn from(x: f32) -> Self {
        KalkValue::Number(float!(x), float!(0), None)
    }
}

impl From<i128> for KalkValue {
    fn from(x: i128) -> Self {
        KalkValue::Number(float!(x), float!(0), None)
    }
}

impl From<i64> for KalkValue {
    fn from(x: i64) -> Self {
        KalkValue::Number(float!(x), float!(0), None)
    }
}

impl From<i32> for KalkValue {
    fn from(x: i32) -> Self {
        KalkValue::Number(float!(x), float!(0), None)
    }
}

#[cfg(test)]
mod tests {
    use crate::kalk_value::{spaced, KalkValue, ScientificNotationFormat};
    use crate::test_helpers::cmp;

    use super::ScientificNotation;

    #[test]
    fn test_spaced() {
        assert_eq!(spaced("1"), String::from("1"));
        assert_eq!(spaced("10"), String::from("10"));
        assert_eq!(spaced("100"), String::from("100"));
        assert_eq!(spaced("1000"), String::from("1000"));
        assert_eq!(spaced("10000"), String::from("10 000"));
        assert_eq!(spaced("100000"), String::from("100 000"));
        assert_eq!(spaced("1000000"), String::from("1 000 000"));
        assert_eq!(spaced("10000000"), String::from("10 000 000"));
        assert_eq!(spaced("1.12345"), String::from("1.12345"));
        assert_eq!(spaced("10.12345"), String::from("10.12345"));
        assert_eq!(spaced("100.12345"), String::from("100.12345"));
        assert_eq!(spaced("1000.12345"), String::from("1000.12345"));
        assert_eq!(spaced("10000.12345"), String::from("10 000.12345"));
        assert_eq!(spaced("100000.12345"), String::from("100 000.12345"));
        assert_eq!(spaced("1000000.12345"), String::from("1 000 000.12345"));
        assert_eq!(spaced("10000000.12345"), String::from("10 000 000.12345"));
    }

    #[test]
    fn test_add_complex() {
        let in_out = vec![
            ((0f64, 0f64), (0f64, 0f64), (0f64, 0f64)),
            ((2f64, 0f64), (3f64, 4f64), (5f64, 4f64)),
            ((0f64, 2f64), (3f64, 4f64), (3f64, 6f64)),
            ((3f64, -2f64), (-3f64, 4f64), (0f64, 2f64)),
        ];

        for (a, b, expected_result) in in_out {
            let actual_result = KalkValue::Number(float!(a.0), float!(a.1), None)
                .add_without_unit(&KalkValue::Number(float!(b.0), float!(b.1), None))
                .unwrap();
            assert_eq!(actual_result.to_f64(), expected_result.0);
            assert_eq!(actual_result.imaginary_to_f64(), expected_result.1);
        }
    }

    #[test]
    fn test_sub_complex() {
        let in_out = vec![
            ((0f64, 0f64), (0f64, 0f64), (0f64, 0f64)),
            ((2f64, 0f64), (3f64, 4f64), (-1f64, -4f64)),
            ((0f64, 2f64), (3f64, 4f64), (-3f64, -2f64)),
            ((3f64, -2f64), (-3f64, 4f64), (6f64, -6f64)),
        ];

        for (a, b, expected_result) in in_out {
            let actual_result = KalkValue::Number(float!(a.0), float!(a.1), None)
                .sub_without_unit(&KalkValue::Number(float!(b.0), float!(b.1), None))
                .unwrap();
            assert_eq!(actual_result.to_f64(), expected_result.0);
            assert_eq!(actual_result.imaginary_to_f64(), expected_result.1);
        }
    }

    #[test]
    fn test_mul_complex() {
        let in_out = vec![
            ((0f64, 0f64), (0f64, 0f64), (0f64, 0f64)),
            ((2f64, 0f64), (3f64, 4f64), (6f64, 8f64)),
            ((0f64, 2f64), (3f64, 4f64), (-8f64, 6f64)),
            ((3f64, -2f64), (-3f64, 4f64), (-1f64, 18f64)),
        ];

        for (a, b, expected_result) in in_out {
            let actual_result = KalkValue::Number(float!(a.0), float!(a.1), None)
                .mul_without_unit(&KalkValue::Number(float!(b.0), float!(b.1), None))
                .unwrap();
            assert_eq!(actual_result.to_f64(), expected_result.0);
            assert_eq!(actual_result.imaginary_to_f64(), expected_result.1);
        }
    }

    #[test]
    fn test_div_complex() {
        let in_out = vec![
            ((2f64, 0f64), (3f64, 4f64), (0.24f64, -0.32f64)),
            ((0f64, 2f64), (3f64, 4f64), (0.32f64, 0.24f64)),
            ((3f64, -2f64), (-3f64, 4f64), (-0.68f64, -0.24f64)),
        ];

        for (a, b, expected_result) in in_out {
            let actual_result = KalkValue::Number(float!(a.0), float!(a.1), None)
                .div_without_unit(&KalkValue::Number(float!(b.0), float!(b.1), None))
                .unwrap();
            assert!(cmp(actual_result.to_f64(), expected_result.0));
            assert!(cmp(actual_result.imaginary_to_f64(), expected_result.1));
        }
    }

    #[test]
    fn test_pow_complex() {
        let in_out = vec![
            ((2f64, 0f64), (0f64, 3f64), (-0.4869944f64, 0.8734050f64)),
            ((2f64, 0f64), (2f64, 3f64), (-1.9479776f64, 3.4936203f64)),
            ((0f64, 2f64), (0f64, 3f64), (-0.0043748f64, 0.0078460f64)),
            ((3f64, 2f64), (0f64, 3f64), (-0.1304148f64, -0.111153f64)),
            ((3f64, 2f64), (4f64, 3f64), (28.8577819f64, -2.422530f64)),
            ((-9f64, 0f64), (0.5f64, 0f64), (0f64, 3f64)),
            ((-9f64, 0f64), (-0.5f64, 0f64), (0f64, -1f64 / 3f64)),
            (
                (3f64, 0f64),
                (0f64, 1f64 / 3f64),
                (0.9336932f64, 0.3580738f64),
            ),
            (
                (3f64, 4f64),
                (0f64, 1f64 / 4f64),
                (0.7297490f64, 0.3105648f64),
            ),
        ];

        for (a, b, expected_result) in in_out {
            let actual_result = KalkValue::Number(float!(a.0), float!(a.1), None)
                .pow_without_unit(&KalkValue::Number(float!(b.0), float!(b.1), None))
                .unwrap();
            assert!(cmp(actual_result.to_f64(), expected_result.0));
            assert!(cmp(actual_result.imaginary_to_f64(), expected_result.1));
        }
    }

    #[test]
    fn test_to_string_pretty() {
        let in_out = vec![
            (float!(0.99999), float!(0.0), "0.99999 ≈ 1"),
            (float!(0.00000001), float!(0.0), "0.00000001 ≈ 10^-8"),
            (float!(-0.99999), float!(0.0), "-0.99999 ≈ -1"),
            (float!(0.0), float!(0.99999), "0.99999i ≈ i"),
            (float!(0.000000001), float!(0.0), "10^-9 ≈ 0"),
            (float!(0.0), float!(0.000000001), "10^-9 i ≈ 0"),
            (
                float!(0.99999),
                float!(0.999999),
                "0.99999 + 0.999999i ≈ 1 + i",
            ),
            (float!(1.0), float!(0.99999), "1 + 0.99999i ≈ 1 + i"),
            (
                float!(-0.99999),
                float!(0.999999),
                "-0.99999 + 0.999999i ≈ -1 + i",
            ),
            (
                float!(0.99999),
                float!(-0.999999),
                "0.99999 - 0.999999i ≈ 1 - i",
            ),
            (float!(-1.0), float!(0.99999), "-1 + 0.99999i ≈ -1 + i"),
            (float!(1.0), float!(-0.99999), "1 - 0.99999i ≈ 1 - i"),
            (float!(-0.99999), float!(1.0), "-0.99999 + i ≈ -1 + i"),
            (float!(0.99999), float!(-1.0), "0.99999 - i ≈ 1 - i"),
            (
                float!(0.000000001),
                float!(0.000000001),
                "10^-9 + 10^-9 i ≈ 0",
            ),
            (float!(1.0), float!(0.000000001), "1 + 10^-9 i ≈ 1"),
            (float!(0.000000001), float!(1.0), "10^-9 + i ≈ i"),
            (float!(-1.0), float!(0.000000001), "-1 + 10^-9 i ≈ -1"),
            (float!(0.000000001), float!(-1.0), "10^-9 - i ≈ -i"),
            (float!(10e-17), float!(1.0), "10^-16 + i ≈ i"),
            (float!(1.0), float!(10e-17), "1 + 10^-16 i ≈ 1"),
            (float!(10e-16), float!(0.0), "10^-15 ≈ 0"),
            (float!(3.00000000004), float!(0.0), "3"),
        ];
        for (real, imaginary, output) in in_out {
            let result = KalkValue::Number(real, imaginary, None)
                .to_string_pretty(ScientificNotationFormat::Normal);
            assert_eq!(output, result);
        }
    }

    #[test]
    fn test_eng_mode() {
        let in_out = vec![
            (0.0, 0, false, "0"),
            // Tests the rem_euclid implementation (Negative exponent)
            (1.23, -1, false, "123×10^-3"),
            (1.23, -2, false, "12.3×10^-3"),
            (1.23, -3, false, "1.23×10^-3"),
            (1.23, -4, false, "123×10^-6"),
            // Positive Exponents
            (1.23, 0, false, "1.23×10^0"),
            (1.23, 1, false, "12.3×10^0"),
            (1.23, 2, false, "123×10^0"),
            (1.23, 3, false, "1.23×10^3"),
            (1.23, 4, false, "12.3×10^3"),
            (1.23, 5, false, "123×10^3"),
            (1.23, 6, false, "1.23×10^6"),
            // Negative Mantissa
            (-1.23, 0, false, "-1.23×10^0"),
            (-1.23, 1, false, "-12.3×10^0"),
            (-1.23, 2, false, "-123×10^0"),
            (-1.23, 3, false, "-1.23×10^3"),
            (-1.23, 4, false, "-12.3×10^3"),
            (-1.23, 5, false, "-123×10^3"),
            (-1.23, 6, false, "-1.23×10^6"),
            // Imaginary Numbers
            (5.0, 0, true, "5×10^0 i"),
            (5.0, 1, true, "50×10^0 i"),
            (5.0, 2, true, "500×10^0 i"),
            (5.0, 3, true, "5×10^3 i"),
            (1.23, 0, true, "1.23×10^0 i"),
            (0.0, 0, true, "0i"),
        ];
        for (value, exponent, imaginary, output) in in_out {
            let sci = ScientificNotation {
                value,
                exponent: exponent + 1,
                imaginary,
            };

            assert_eq!(
                sci.to_string_format(ScientificNotationFormat::Engineering),
                output
            );
        }
    }
}
