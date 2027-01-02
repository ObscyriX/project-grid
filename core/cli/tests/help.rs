use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aic"))
        .args(args)
        .env_remove("AIC_SERVER")
        .env_remove("AIC_TOKEN")
        .env_remove("AIC_HOME")
        .output()
        .expect("aic runs")
}

fn has_standalone_pi(text: &str) -> bool {
    text.split(|character: char| !character.is_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("pi"))
}

fn assert_no_product_name(text: &str) {
    assert!(!has_standalone_pi(text), "{text:?}");
}

#[test]
fn help_is_successful_and_engine_neutral() {
    let output = run(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert_no_product_name(&String::from_utf8_lossy(&output.stdout));
    assert_no_product_name(&String::from_utf8_lossy(&output.stderr));
}

#[test]
fn wrong_usage_error_is_engine_neutral() {
    let output = run(&["frobnicate"]);
    assert_eq!(output.status.code(), Some(2));
    assert_no_product_name(&String::from_utf8_lossy(&output.stderr));
}

#[test]
fn unreachable_server_error_is_engine_neutral() {
    let output = run(&[
        "projects",
        "--server",
        "http://127.0.0.1:9",
        "--token",
        "test",
    ]);
    assert_eq!(output.status.code(), Some(3));
    assert_no_product_name(&String::from_utf8_lossy(&output.stderr));
}
