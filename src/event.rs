#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OrderEvent {
    //48bytes
    order_id: u32,
    sequence_number: u64,
    timestamp_ns: u64,
    pub kind: OrderEventKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderEventKind {
    OrderInitialized { total_quantity: u64 },
    OrderSubmitted,
    OrderAccepted,
    OrderRejectedByRisk(RiskRejectionReason),
    OrderRejectedByExchange(ExchangeRejectionReason),
    OrderFailedToSend(SendFailureReason),
    Fill { trade_id: u32, quantity: u64 },
    CancelRequested,
    OrderCanceled,
    CancelRejected(CancelRejectionReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskRejectionReason {
    MaxQuantityExceeded { quantity: u64 },
    MaxNotionalExceeded { price: u32, quantity: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangeRejectionReason {
    InsufficientMargin { required: u32 },
    InvalidPrice { price: u32 },
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelRejectionReason {
    OrderAlreadyFilled { filled_quantity: u64 },
    OrderNotFound,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendFailureReason {
    ConnectionFailed { port: u16 },
    SerializationFailed { field: &'static str },
}

impl OrderEvent {
    pub(crate) fn new(
        order_id: u32,
        sequence_number: u64,
        timestamp_ns: u64,
        kind: OrderEventKind,
    ) -> Self {
        Self {
            order_id,
            sequence_number,
            timestamp_ns,
            kind,
        }
    }

    pub(crate) fn order_id(&self) -> u32 {
        self.order_id
    }
}
