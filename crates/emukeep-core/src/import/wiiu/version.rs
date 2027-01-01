use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Against {
    Newer(u32),
    Same,
    Older(u32),
}

pub(super) fn against(incoming: u32, installed: u32) -> Against {
    match incoming.cmp(&installed) {
        Ordering::Greater => Against::Newer(installed),
        Ordering::Equal => Against::Same,
        Ordering::Less => Against::Older(installed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_judged_as_a_number_against_the_installed_one() {
        assert_eq!(against(10, 9), Against::Newer(9));
        assert_eq!(against(9, 9), Against::Same);
        assert_eq!(against(9, 10), Against::Older(10));
    }
}
