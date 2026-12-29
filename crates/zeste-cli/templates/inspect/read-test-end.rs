    assert!(failures.is_empty(), "{{}} tables not read:\n{{}}", failures.len(), failures.join("\n"));
    println!("{{rows}} rows read from {tables} tables");
}}
