pub mod auto;
pub mod context;
pub mod coord;
pub mod focus;
pub mod manager;
pub mod relative;
pub mod transform;
mod transform_line;

pub fn add(left: u64, right: u64) -> u64 {
    left + right
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_works() {
        let result = add(2, 2);
        assert_eq!(result, 4);
    }
}
