use serde_json::{Value, json};

fn main() {
    let cases: Vec<Value> = serde_json::from_reader(std::io::stdin()).unwrap();
    for case in cases {
        let mut projects = case["projects"].clone();
        let result = ion_core::update(
            &mut projects,
            case["route"].as_str().unwrap(),
            &case["data"],
            &json!([]),
        );
        let result = match result {
            Ok(value) => json!({"Ok":value}),
            Err(error) => json!({"Err":error}),
        };
        println!("{}", json!({"projects":projects,"result":result}));
    }
}
