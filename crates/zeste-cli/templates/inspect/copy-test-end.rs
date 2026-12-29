    Db::connect(&rebuild)
        .unwrap()
        .batch_execute(&format!("DROP SCHEMA {{SCHEMA}} CASCADE"))
        .await
        .unwrap();
    assert!(failures.is_empty(), "{{}} tables not copied:\n{{}}", failures.len(), failures.join("\n"));
    println!("{{rows}} rows copied from {tables} tables and read back the same");
}}
