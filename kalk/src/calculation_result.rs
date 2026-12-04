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
    equation_variable: Option<String>,
    equation_variables: Vec<String>,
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
            equation_variable,
            equation_variables,
        }
    }

    pub(crate) fn set_exact_form(&mut self, form: String, expected: f64) {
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
            self.exact_form = Some(form);
        }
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
                let mut numeric = self.value.to_string_pretty_radix_numeric(10, format);
                if numeric == "0" && self.value.to_f64() != 0.0 && exact != "0" {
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

        let value = if self.radix == 10 {
            self.value.to_string_pretty_radix(10, format)
        } else {
            format!(
                "{}\n{}",
                self.value.to_string_pretty_radix(10, format),
                self.value.to_string_pretty_radix(self.radix, format),
            )
        };

        let decimal_count = if let Some(dot_index) = value.chars().position(|c| c == '.') {
            let end_index = value
                .chars()
                .position(|c| c == ' ' || c == 'i')
                .unwrap_or(value.len())
                - 1;

            end_index.saturating_sub(dot_index)
        } else {
            0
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

        if self.is_approximation || decimal_count == 10 {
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
