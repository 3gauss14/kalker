#[cfg(test)]
mod tests {
    use std::{fs::File, io::Read, path::PathBuf};
    use test_case::test_case;

    use crate::kalk_value::KalkValue;

    fn eval_file(name: &str) -> KalkValue {
        let mut path = PathBuf::new();
        path.push(env!("CARGO_MANIFEST_DIR"));
        path.push("..");
        path.push("tests");
        path.push(name);
        path.set_extension("kalker");

        let mut file_content = String::new();
        File::open(path)
            .unwrap()
            .read_to_string(&mut file_content)
            .unwrap();
        let mut context = crate::parser::Context::new();

        #[cfg(feature = "rug")]
        return crate::parser::eval(&mut context, &file_content, 58)
            .unwrap()
            .unwrap()
            .get_value();

        #[cfg(not(feature = "rug"))]
        crate::parser::eval(&mut context, &file_content)
            .unwrap()
            .unwrap()
            .get_value()
    }

    #[test]
    fn toolkit_matrix_validation_is_not_replaced_by_elementwise_errors() {
        let mut context = crate::parser::Context::new();
        let expression = "orthogonalize([1, 2; 2, 4])";
        #[cfg(feature = "rug")]
        let result = crate::parser::eval(&mut context, expression, 58);
        #[cfg(not(feature = "rug"))]
        let result = crate::parser::eval(&mut context, expression);
        assert!(matches!(
            result,
            Err(crate::errors::KalkError::EvaluationError(message))
                if message.contains("linearly dependent")
        ));
    }

    #[test]
    fn conventional_call_spellings_preserve_results_and_scope() {
        fn result(input: &str) -> f64 {
            let mut context = crate::parser::Context::new();
            #[cfg(feature = "rug")]
            let value = crate::parser::eval(&mut context, input, 128);
            #[cfg(not(feature = "rug"))]
            let value = crate::parser::eval(&mut context, input);
            value.unwrap_or_else(|error| panic!("{}: {:?}", input, error)).unwrap().to_f64()
        }
        for (symbol, ascii) in [
            ("ζ(2)", "zeta(2)"),
            ("Li(2,0.5)", "polylog(2,0.5)"),
            ("β(2)", "beta_dirichlet(2)"),
            ("W(1)", "lambertw(1)"),
            ("ℜ(3+4i)", "Re(3+4i)"),
            ("ℑ(3+4i)", "Im(3+4i)"),
            ("ζ=7; ζ(2)", "14"),
            ("myfn(β)=β(2); myfn(3)", "6"),
            ("ζ(x)=x+1; ζ(2)", "3"),
        ] {
            assert_eq!(result(symbol), result(ascii), "{symbol}");
        }
    }

    fn is_true(x: KalkValue) -> bool {
        if let KalkValue::Boolean(boolean) = x {
            boolean
        } else {
            false
        }
    }

    #[test_case("ambiguities/comparison_in_function")]
    #[test_case("ambiguities/fn_call_no_parenthesis")]
    #[test_case("basics")]
    #[test_case("comparisons")]
    #[test_case("comprehensions")]
    #[test_case("equations")]
    #[test_case("equation_systems")]
    #[test_case("derivation")]
    #[test_case("functions")]
    #[test_case("groups")]
    #[test_case("integration")]
    #[test_case("matrices/operations")]
    #[test_case("matrices/transpose")]
    #[test_case("precedence")]
    #[test_case("unicode")]
    #[test_case("radix")]
    #[test_case("recursion")]
    #[test_case("redefining")]
    #[test_case("sum")]
    #[test_case("variables")]
    #[test_case("vectors")]
    #[test_case("zeta")]
    #[test_case("toolkit_zeros")]
    #[test_case("toolkit_algebra")]
    #[test_case("toolkit_special")]
    #[test_case("toolkit_integrals")]
    #[test_case("everyday_scalars")]
    fn test_file(name: &str) {
        assert!(is_true(eval_file(name)));
    }
}
