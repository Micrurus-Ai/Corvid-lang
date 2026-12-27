//! How `merge` and `ordered_by` put streams' items in order, as code
//! generation passes it to a built program's runtime. One table, so the
//! code a call is compiled with and the order the runtime reads from it
//! cannot disagree.

/// The order of a merged or ordered stream's items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeOrder {
    /// Every item of the first stream, then of the second, and so on.
    Fifo,
    /// One item from each stream that still has items, in turn.
    FairRoundRobin,
    /// Every item, in the order `list.sort()` uses.
    Sorted,
}

impl MergeOrder {
    /// The number a built program passes for this order.
    pub fn code(self) -> i64 {
        match self {
            MergeOrder::Fifo => 0,
            MergeOrder::FairRoundRobin => 1,
            MergeOrder::Sorted => 2,
        }
    }

    /// The order a built program passed as `code`.
    pub fn of_code(code: i64) -> Option<MergeOrder> {
        [MergeOrder::Fifo, MergeOrder::FairRoundRobin, MergeOrder::Sorted]
            .into_iter()
            .find(|order| order.code() == code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_order_reads_back_from_its_code() {
        for order in [MergeOrder::Fifo, MergeOrder::FairRoundRobin, MergeOrder::Sorted] {
            assert_eq!(MergeOrder::of_code(order.code()), Some(order));
        }
        assert_eq!(MergeOrder::of_code(3), None);
    }
}
