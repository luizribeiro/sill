#[path = "ivrs/ivhd.rs"]
mod ivhd;

#[derive(Debug, Eq, PartialEq)]
enum ParseError {
    BlockLength,
    IvhdEncoding,
}
