use super::decode;

#[test]
fn a_segment_is_decoded() {
    assert_eq!(decode("a%20b%2Fc"), "a b/c");
    assert_eq!(decode("%zz%4"), "%zz%4");
    assert_eq!(decode("Br%C3%A9st"), "Brést");
}
