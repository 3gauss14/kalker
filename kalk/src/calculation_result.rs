use wasm_bindgen::prelude::wasm_bindgen;

use crate::kalk_value::{
    ComplexNumberType, KalkValue, ScientificNotation, ScientificNotationFormat,
};

#[wasm_bindgen]
pub struct CalculationResult {
    value: KalkValue,
    radix: u8,
    is_approximation: bool,
    exact_form: Option<String>,
    exact_is_integer: bool,
    exact_explanation: Option<&'static str>,
    equation_variable: Option<String>,
    equation_variables: Vec<String>,
    trace: Option<(String, String)>,
}

// Wraps around KalkValue since enums don't work
// with the javascript bindings.
#[wasm_bindgen]
impl CalculationResult {
    /// Create a new CalculationResult
    ///
    /// # Arguments
    /// * `value` - The calculated value
    /// * `radix` - The numerical base for display
    /// * `is_approximation` - Whether the result is an approximation
    /// * `equation_variable` - Single variable name (for backward compatibility)
    /// * `equation_variables` - Vector of variable names (for equation systems)
    pub(crate) fn new(
        value: KalkValue,
        radix: u8,
        is_approximation: bool,
        equation_variable: Option<String>,
        equation_variables: Vec<String>,
    ) -> Self {
        CalculationResult {
            value,
            radix,
            is_approximation,
            exact_form: None,
            exact_is_integer: false,
            exact_explanation: None,
            equation_variable,
            equation_variables,
            trace: None,
        }
    }

    pub(crate) fn set_exact_rational(&mut self, rational: &num_rational::BigRational) {
        self.exact_form = Some(crate::exact::display(rational));
        self.exact_is_integer = rational.is_integer();
        self.exact_explanation = Some(
            "Exact arithmetic evaluated the written digits as integers or reduced fractions, without rounding intermediate operations.",
        );
    }

    pub(crate) fn set_exact_form(
        &mut self,
        form: String,
        expected: f64,
        explanation: &'static str,
    ) {
        let evaluated = self.value.to_f64();
        // Keep the symbolic hint only when the numerical evaluation agrees.
        let error = (evaluated - expected).abs();
        let agrees = if expected == 0.0 {
            error <= 8.0 * f64::EPSILON
        } else {
            error <= 1e-9 * evaluated.abs().max(expected.abs())
        };
        if self.equation_variable.is_none()
            && self.equation_variables.is_empty()
            && matches!(&self.value, KalkValue::Number(_, _, None))
            && !self.value.has_imaginary()
            && evaluated.is_finite()
            && expected.is_finite()
            && agrees
        {
            self.exact_is_integer = form.parse::<i128>().is_ok();
            self.exact_form = Some(form);
            self.exact_explanation = Some(explanation);
        }
    }

    /// A proven exact display form, when supported for this expression.
    #[wasm_bindgen(js_name = exactForm)]
    pub fn exact_form(&self) -> Option<String> {
        self.exact_form.clone()
    }

    /// Whether a scalar result is available only as a numerical evaluation.
    #[wasm_bindgen(js_name = isApproximation)]
    pub fn is_approximation(&self) -> bool {
        self.exact_form.is_none()
            && (self.is_approximation || matches!(&self.value, KalkValue::Number(..)))
    }

    pub(crate) fn set_trace(&mut self, trace: Option<(String, String)>) {
        self.trace = trace;
    }

    pub(crate) fn append_trace(&mut self, en: String, ru: String) {
        if let Some((a, b)) = &mut self.trace {
            a.push('\n');
            a.push_str(&en);
            b.push('\n');
            b.push_str(&ru);
        } else {
            self.trace = Some((en, ru));
        }
    }

    /// Explain the provenance without claiming a certified numerical error bound.
    #[wasm_bindgen(js_name = explanation)]
    pub fn explanation(&self) -> String {
        self.explanation_language("en")
    }

    #[wasm_bindgen(js_name = localizedExplanation)]
    pub fn explanation_language(&self, tag: &str) -> String {
        let russian = crate::locale::Locale::from_tag(tag) == Some(crate::locale::Locale::Russian);
        let reason = self.exact_explanation.unwrap_or_else(|| if self.is_approximation() {
            "The numerical backend evaluated this expression; no exact form was proven for this result."
        } else {
            "This result has no exact scalar form to display."
        });
        let mut reason = if russian {
            crate::locale::detail_ru(reason).into_owned()
        } else {
            reason.into()
        };
        if let Some((en, ru)) = &self.trace {
            reason.push('\n');
            reason.push_str(if russian { ru } else { en });
        }
        reason
    }

    #[allow(dead_code)]
    pub(crate) fn get_value(self) -> KalkValue {
        self.value
    }

    #[wasm_bindgen(js_name = toString)]
    pub fn to_js_string(&self) -> String {
        self.to_string()
    }

    #[wasm_bindgen(js_name = toStringBig)]
    pub fn to_string_big(&self) -> String {
        self.value.to_string_big()
    }

    #[wasm_bindgen(js_name = toPrettyStringWithFormat)]
    pub fn to_string_pretty_format(&self, format: ScientificNotationFormat) -> String {
        if self.radix == 10 {
            if let Some(exact) = &self.exact_form {
                let (finite, nonzero) = match &self.value {
                    KalkValue::Number(real, ..) => (real.is_finite(), *real != 0.0),
                    _ => (false, false),
                };
                if !finite
                    || (!nonzero && exact != "0")
                    || (self.exact_is_integer && exact.len() <= 30)
                {
                    return format!("= {}", exact);
                }
                let mut numeric = self.value.to_string_pretty_radix_numeric(10, format);
                if numeric == "0" && nonzero && exact != "0" {
                    numeric = self
                        .value
                        .to_scientific_notation(ComplexNumberType::Real)
                        .to_string_format(format);
                }
                return if exact == &numeric {
                    format!("= {}", exact)
                } else {
                    format!("= {} ≈ {}", exact, numeric)
                };
            }
        }

        if self.radix != 10 && self.exact_is_integer {
            if let Some(exact) = &self.exact_form {
                if let Some(integer) = num_bigint::BigInt::parse_bytes(exact.as_bytes(), 10) {
                    let suffix =
                        crate::text_utils::normal_to_subscript(self.radix.to_string().chars());
                    return format!(
                        "= {}\n{}{}",
                        exact,
                        integer.to_str_radix(u32::from(self.radix)),
                        suffix
                    );
                }
            }
        }

        let value = if self.radix == 10 {
            self.value.to_string_pretty_radix_numeric(10, format)
        } else {
            format!(
                "{}\n{}",
                self.value.to_string_pretty_radix_numeric(10, format),
                self.value
                    .to_string_pretty_radix_numeric(self.radix, format),
            )
        };

        let equation_variable = if let Some(name) = &self.equation_variable {
            format!("{} ", name)
        } else {
            String::new()
        };

        let vars_display = if self.equation_variables.len() > 1 {
            let sorted_vars = {
                let mut v = self.equation_variables.clone();
                v.sort();
                v
            };
            format!("({}) ", sorted_vars.join(", "))
        } else {
            String::new()
        };

        if self.is_approximation() || self.radix != 10 && self.exact_form.is_some() {
            format!("{}{}≈ {}", vars_display, equation_variable, value)
        } else {
            format!("{}{}= {}", vars_display, equation_variable, value)
        }
    }

    #[wasm_bindgen(js_name = toPrettyString)]
    pub fn to_string_pretty(&self) -> String {
        self.to_string_pretty_format(ScientificNotationFormat::Normal)
    }

    #[wasm_bindgen(js_name = getValue)]
    pub fn to_f64(&self) -> f64 {
        self.value.to_f64()
    }

    #[wasm_bindgen(js_name = getImaginaryValue)]
    pub fn imaginary_to_f64(&self) -> f64 {
        self.value.imaginary_to_f64()
    }

    #[wasm_bindgen(js_name = setRadix)]
    pub fn set_radix(&mut self, radix: u8) -> bool {
        if !(2..=36).contains(&radix) {
            return false;
        }

        self.radix = radix;

        true
    }

    #[wasm_bindgen(js_name = toScientificNotation)]
    pub fn to_scientific_notation_js(
        &self,
        complex_number_type: ComplexNumberType,
    ) -> ScientificNotation {
        self.value.to_scientific_notation(complex_number_type)
    }

    #[wasm_bindgen(js_name = estimate)]
    pub fn estimate_js(&self) -> Option<String> {
        self.value.estimate().map(|x| x.value)
    }
}

impl CalculationResult {
    /// Borrow the typed numerical result for Rust consumers.
    pub fn radix(&self) -> u8 {
        self.radix
    }
    pub fn equation_label(&self) -> String {
        if let Some(name) = &self.equation_variable {
            return format!("{name} ");
        }
        if self.equation_variables.len() > 1 {
            let mut vars = self.equation_variables.clone();
            vars.sort();
            return format!("({}) ", vars.join(", "));
        }
        String::new()
    }
    pub fn value(&self) -> &KalkValue {
        &self.value
    }
}

impl std::fmt::Display for CalculationResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.value)
    }
}

#[cfg(test)]
mod symbolic_output_tests {
    use crate::parser::{self, Context};

    fn result(input: &str, angle_unit: &str) -> super::CalculationResult {
        let mut context = Context::new().set_angle_unit(angle_unit);
        #[cfg(feature = "rug")]
        let result = parser::eval(&mut context, input, 128);
        #[cfg(not(feature = "rug"))]
        let result = parser::eval(&mut context, input);
        result.unwrap().unwrap()
    }

    #[test]
    fn exact_symbolic_forms_use_expression_structure() {
        for (expr, label) in [
            ("zeta(2)", "π²/6"),
            ("zeta(4)", "π⁴/90"),
            ("2*zeta(2)", "π²/3"),
            ("zeta(2)*6/pi^2", "1"),
            ("1/3+1/7", "10/21"),
            ("0.1+0.2", "3/10"),
            ("sqrt(8)+sqrt(2)", "3√2"),
            ("1/sqrt(2)", "√2/2"),
            ("sin(pi/3)", "√3/2"),
            ("cos(pi/4)", "√2/2"),
            ("ln(exp(3))/7", "3/7"),
            ("beta_dirichlet(1)", "π/4"),
        ] {
            let result = result(expr, "rad");
            let display = result.to_string_pretty();
            let plain = format!("= {label}");
            assert!(
                display == plain || display.starts_with(&format!("{plain} ≈ ")),
                "{}: {}",
                expr,
                display
            );
        }
        let degrees = result("sin(60)", "deg").to_string_pretty();
        assert!(degrees.starts_with("= √3/2 ≈ "), "{}", degrees);
    }

    #[test]
    fn exact_literals_use_the_written_digits_and_not_the_rounded_float() {
        let display = result("0.99999999999999999999", "rad").to_string_pretty();
        assert!(
            display.starts_with("= 99999999999999999999/100000000000000000000"),
            "{}",
            display
        );
        let display = result("1E-11", "rad").to_string_pretty();
        assert!(display.starts_with("= 1/100000000000 "), "{}", display);
        let no_false_cancellation = result("1-0.99999999999999999999", "rad").to_string_pretty();
        assert_ne!(no_false_cancellation, "= 1");
    }

    #[test]
    fn exact_arithmetic_preserves_large_results_and_literal_provenance() {
        for (expr, expected) in [
            (
                "2^256",
                "115792089237316195423570985008687907853269984665640564039457584007913129639936",
            ),
            (
                "50!",
                "30414093201713378043612608166064768844377641568960512000000000000",
            ),
            ("9007199254740993-9007199254740992", "1"),
            ("0.99999999999999999999-1", "-1/100000000000000000000"),
            ("(1e400+1)-1e400", "1"),
            ("(1/7)^(-4)", "2401"),
            ("0xFF/0b10", "255/2"),
            ("123 456_10 / 25", "123456/25"),
            ("(25%)/2", "1/8"),
        ] {
            let value = result(expr, "rad");
            assert_eq!(value.exact_form().as_deref(), Some(expected), "{}", expr);
            assert!(!value.is_approximation(), "{}", expr);
        }
        let large_radix = result("0x20000000000001", "rad");
        assert_eq!(
            large_radix.to_string_pretty(),
            "= 9007199254740993\n20000000000001₁₆"
        );
        let tiny = result("1/(1-0.99999999999999999999)", "rad");
        assert_eq!(tiny.to_string_pretty(), "= 100000000000000000000");
        assert_eq!(tiny.to_f64(), 1e20);
        assert!(tiny.explanation().contains("written digits"));
        assert_eq!(result("1/(3-3.0000000000000000001)", "rad").to_f64(), -1e19);
    }

    #[test]
    fn exact_variables_are_lazy_and_ans_is_a_snapshot() {
        let mut context = Context::new();
        let mut evaluate = |input: &str| {
            #[cfg(feature = "rug")]
            return parser::eval(&mut context, input, 128);
            #[cfg(not(feature = "rug"))]
            return parser::eval(&mut context, input);
        };
        let mut check = |input: &str, expected: &str| {
            let actual = evaluate(input).unwrap().unwrap();
            assert_eq!(actual.exact_form().as_deref(), Some(expected), "{input}");
        };
        check("a=1/3; a+1/3", "2/3");
        check("ans+1/3", "1");
        check("b=a; a=2/7; b", "2/7");
        check("a=1/5; b", "1/5");
        assert!(evaluate("a=1/9; 1+").is_err());
        assert_eq!(
            evaluate("b").unwrap().unwrap().exact_form().as_deref(),
            Some("1/5")
        );
        assert_eq!(
            evaluate("1/7; ans+1/7")
                .unwrap()
                .unwrap()
                .exact_form()
                .as_deref(),
            Some("2/7")
        );
        assert_eq!(
            evaluate("a=sin(30); b").unwrap().unwrap().exact_form(),
            None
        );
        assert_eq!(evaluate("ans+1").unwrap().unwrap().exact_form(), None);
        for input in ["1/0", "1/((1e20+1)-1e20-1)"] {
            assert!(
                evaluate(input)
                    .err()
                    .unwrap()
                    .to_string()
                    .contains("Division by zero"),
                "{}",
                input
            );
        }
    }

    #[test]
    fn explanation_distinguishes_identities_from_numerical_results() {
        let identity = result("sqrt(8)", "rad");
        assert_eq!(identity.exact_form().as_deref(), Some("2√2"));
        assert!(identity.explanation().contains("Perfect-square"));
        let no_guess = result("sin(asin(1/3))", "rad").to_string_pretty();
        assert!(
            no_guess.starts_with("≈ ") && !no_guess.contains("1/3"),
            "{}",
            no_guess
        );
        for input in ["sin(30)", "ln(-1)", "sqrt(-2)", "2^(1/3)", "0^0"] {
            let calculation = result(input, "rad");
            assert_eq!(calculation.exact_form(), None, "{input}");
            assert!(calculation.is_approximation());
            assert!(calculation.explanation().contains("no exact form"));
        }
    }

    #[test]
    fn output_radix_validation_matches_supported_digits() {
        let mut result = result("42", "rad");
        assert!(result.set_radix(36));
        assert!(!result.set_radix(37));
        assert!(!result.set_radix(1));
    }

    #[test]
    fn numeric_fallback_never_borrows_a_symbolic_identity() {
        for expr in [
            "1.6449340668",
            "zeta(2.00000000000000001)",
            "zeta(2.000001)",
            "sin(30)",
        ] {
            let display = result(expr, "rad").to_string_pretty();
            assert!(!display.contains("π²/6"), "{}: {}", expr, display);
            assert!(!display.starts_with("= √3/2"), "{}: {}", expr, display);
        }
        let mut result = result("zeta(2)", "rad");
        assert!(!result.to_string_big().contains("π²/6"));
        assert!(result.set_radix(16));
        assert!(!result.to_string_pretty().contains("π²/6"));
    }
}
