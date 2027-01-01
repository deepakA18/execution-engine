use std::collections::HashMap;

use crate::event::{OrderEvent, OrderEventKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderStatus {
    Initialized,
    Filled,
    PartiallyFilled,
    Canceled,
    Accepted,
    RejectedByRisk,
    FailedToSend,
    RejectedByExchange,
    Submitted,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Order {
    order_id: u32,
    trades: HashMap<u32, u64>,
    filled_quantity: u64,
    total_quantity: u64,
    status: OrderStatus,
    cancel_pending: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderError {
    OverFill,
    ConflictingOrder,
    InvalidQuantity,
    InvalidTransition,
    OrderIdMismatch,
}

impl Order {
    //revisit: current fill allows canceled order to paritial or filled
    pub fn new(total_quantity: u64, order_id: u32) -> Result<Self, OrderError> {
        if total_quantity == 0 {
            return Err(OrderError::InvalidQuantity);
        }
        Ok(Order {
            order_id,
            trades: HashMap::new(),
            filled_quantity: 0,
            total_quantity,
            status: OrderStatus::Initialized,
            cancel_pending: false,
        })
    }

    pub fn apply_fill(&mut self, trade_id: u32, incoming_quantity: u64) -> Result<(), OrderError> {
        if incoming_quantity == 0 {
            return Err(OrderError::InvalidQuantity);
        }

        match self.trades.get(&trade_id) {
            Some(&existing_quantity) => {
                if existing_quantity == incoming_quantity {
                    return Ok(()); //ignore duplicate trade
                } else {
                    return Err(OrderError::ConflictingOrder); //same trade id different quantity conflicting order
                }
            }
            None => {
                let remaining_qty = self.total_quantity - self.filled_quantity;
                if incoming_quantity > remaining_qty {
                    //validating incoming field
                    return Err(OrderError::OverFill);
                }
                self.filled_quantity += incoming_quantity;

                if self.filled_quantity == self.total_quantity {
                    self.status = OrderStatus::Filled;
                } else {
                    self.status = OrderStatus::PartiallyFilled;
                }

                self.trades.insert(trade_id, incoming_quantity);
            }
        }
        Ok(())
    }

    fn apply_event(&mut self, event: &OrderEvent) -> Result<(), OrderError> {
        if self.order_id != event.order_id() {
            return Err(OrderError::OrderIdMismatch);
        }
        match (self.status, event.kind) {
            (OrderStatus::Initialized, OrderEventKind::OrderSubmitted) => {
                Ok(self.status = OrderStatus::Submitted)
            }
            (OrderStatus::Initialized, OrderEventKind::OrderRejectedByRisk(_)) => {
                Ok(self.status = OrderStatus::RejectedByRisk)
            }
            (OrderStatus::Initialized, OrderEventKind::OrderFailedToSend(_)) => {
                Ok(self.status = OrderStatus::FailedToSend)
            }
            (OrderStatus::Submitted, OrderEventKind::OrderAccepted) => {
                Ok(self.status = OrderStatus::Accepted)
            }
            (OrderStatus::Submitted, OrderEventKind::OrderRejectedByExchange(_)) => {
                self.status = OrderStatus::RejectedByExchange;
                Ok(())
            }
            (OrderStatus::Accepted, OrderEventKind::Fill { trade_id, quantity }) => {
                self.apply_fill(trade_id, quantity)
            }
            (OrderStatus::PartiallyFilled, OrderEventKind::Fill { trade_id, quantity }) => {
                self.apply_fill(trade_id, quantity)
            }
            (OrderStatus::Filled, OrderEventKind::Fill { trade_id, quantity }) => {
                self.apply_fill(trade_id, quantity)
            }
            (OrderStatus::Submitted, OrderEventKind::Fill { trade_id, quantity }) => {
                //valid execution can move order directly from Submitted to Filled/PartiallyFilled
                self.apply_fill(trade_id, quantity)
            }
            (OrderStatus::PartiallyFilled, OrderEventKind::OrderAccepted) => {
                //delay acceptance arrives afterward partialfill
                Ok(())
            }
            (OrderStatus::Filled, OrderEventKind::OrderAccepted) => {
                //delay acceptance arrives afterward fill
                Ok(())
            }
            (OrderStatus::Accepted, OrderEventKind::CancelRequested) => {
                self.cancel_pending = true;
                Ok(())
            }
            (OrderStatus::PartiallyFilled, OrderEventKind::CancelRequested) => {
                self.cancel_pending = true;
                Ok(())
            }
            (
                OrderStatus::PartiallyFilled | OrderStatus::Accepted,
                OrderEventKind::OrderCanceled,
            ) => {
                self.cancel_pending = false;
                self.status = OrderStatus::Canceled;
                Ok(())
            }
            (
                OrderStatus::PartiallyFilled | OrderStatus::Filled | OrderStatus::Accepted,
                OrderEventKind::CancelRejected(_),
            ) => {
                self.cancel_pending = false;
                Ok(())
            }

            _ => Err(OrderError::InvalidTransition),
        }
    }

    fn request_cancel(&self) -> Result<bool, OrderError> {
        match self.status {
            OrderStatus::Accepted | OrderStatus::PartiallyFilled => {
                if self.cancel_pending {
                    Ok(false)
                } else {
                    Ok(true)
                }
            }
            _ => Err(OrderError::InvalidTransition),
        }
    }
}

#[cfg(test)]
mod tests {

    use std::assert_eq;

    use crate::{
        event::{
            CancelRejectionReason::{self, OrderNotFound, Unknown},
            ExchangeRejectionReason, RiskRejectionReason, SendFailureReason,
        },
        order::OrderError::InvalidTransition,
    };

    use super::*;

    #[test]
    fn new_order_has_correct_initial_state() {
        let order = Order::new(100, 1).unwrap();

        assert_eq!(order.order_id, 1);
        assert!(order.trades.is_empty());
        assert_eq!(order.filled_quantity, 0);
        assert_eq!(order.total_quantity, 100);
        assert_eq!(order.status, OrderStatus::Initialized);
        assert!(!order.cancel_pending);
    }

    #[test]
    fn invalid_order_creation() {
        let order = Order::new(0, 1);

        assert_eq!(order, Err(OrderError::InvalidQuantity));
    }

    #[test]
    fn partial_fill() {
        let mut order = Order::new(100, 1).unwrap();
        order.apply_fill(42, 30).unwrap();

        assert_eq!(order.trades.get(&42), Some(&30));
        assert_eq!(order.trades.len(), 1);
        assert_eq!(order.filled_quantity, 30);
        assert_eq!(order.status, OrderStatus::PartiallyFilled);
    }

    #[test]
    fn complete_fill() {
        let mut order = Order::new(100, 1).unwrap();
        order.apply_fill(42, 30).unwrap();

        assert_eq!(order.trades.get(&42), Some(&30));
        assert_eq!(order.trades.len(), 1);
        assert_eq!(order.filled_quantity, 30);
        assert_eq!(order.status, OrderStatus::PartiallyFilled);

        order.apply_fill(43, 70).unwrap();
        assert_eq!(order.trades.get(&42), Some(&30));
        assert_eq!(order.trades.get(&43), Some(&70));
        assert_eq!(order.trades.len(), 2);
        assert_eq!(order.filled_quantity, 100);
        assert_eq!(order.status, OrderStatus::Filled);
    }

    #[test]
    fn duplicate_fill() {
        let mut order = Order::new(100, 1).unwrap();
        order.apply_fill(42, 30).unwrap();

        let before_duplicate_fill = order.clone();
        order.apply_fill(42, 30).unwrap();
        assert_eq!(order, before_duplicate_fill);
    }

    #[test]
    fn conflicting_fill() {
        let mut order = Order::new(100, 1).unwrap();
        order.apply_fill(42, 30).unwrap();

        let before_conflicting_fill = order.clone();
        let result = order.apply_fill(42, 50);

        assert_eq!(order, before_conflicting_fill);
        assert_eq!(result, Err(OrderError::ConflictingOrder));
    }

    #[test]
    fn overfill() {
        let mut order = Order::new(100, 1).unwrap();
        order.apply_fill(42, 30).unwrap();

        let before_overfill = order.clone();
        let result = order.apply_fill(43, 71);

        assert_eq!(order, before_overfill);
        assert_eq!(result, Err(OrderError::OverFill));
    }

    #[test]
    fn zero_qty_fill() {
        let mut order = Order::new(100, 1).unwrap();
        let before_zero_qty_fill = order.clone();

        let result = order.apply_fill(42, 0);

        assert_eq!(order, before_zero_qty_fill);
        assert_eq!(result, Err(OrderError::InvalidQuantity));
    }

    #[test]
    fn initialized_order_becomes_submitted() {
        let mut order = Order::new(100, 101).unwrap();
        let event: OrderEvent = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();
        assert_eq!(order.status, OrderStatus::Submitted);
    }

    #[test]
    fn order_id_mismatch_event() {
        let mut order = Order::new(100, 101).unwrap();
        let event: OrderEvent = OrderEvent::new(102, 1, 1, OrderEventKind::OrderSubmitted);
        let snapshot = order.clone();

        let result = order.apply_event(&event);

        assert_eq!(order, snapshot);
        assert_eq!(result, Err(OrderError::OrderIdMismatch));
    }

    #[test]
    fn invalid_transition_with_matching_ids() {
        let mut order = Order::new(100, 101).unwrap();
        let event: OrderEvent = OrderEvent::new(101, 1, 1, OrderEventKind::OrderAccepted);

        let snapshot = order.clone();

        let result = order.apply_event(&event);

        assert_eq!(order, snapshot);
        assert_eq!(result, Err(OrderError::InvalidTransition));
    }

    #[test]
    fn initialized_risk_rejection() {
        let mut order = Order::new(100, 101).unwrap();
        let event: OrderEvent = OrderEvent::new(
            101,
            1,
            1,
            OrderEventKind::OrderRejectedByRisk(RiskRejectionReason::MaxQuantityExceeded {
                quantity: 100,
            }),
        );

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::RejectedByRisk);

        let mut order = Order::new(100, 101).unwrap();
        let event: OrderEvent = OrderEvent::new(
            101,
            1,
            1,
            OrderEventKind::OrderRejectedByRisk(RiskRejectionReason::MaxNotionalExceeded {
                price: 2,
                quantity: 100,
            }),
        );

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::RejectedByRisk);
    }

    #[test]
    fn initialized_order_failed_to_send() {
        let mut order = Order::new(100, 101).unwrap();
        let event: OrderEvent = OrderEvent::new(
            101,
            1,
            1,
            OrderEventKind::OrderFailedToSend(SendFailureReason::ConnectionFailed { port: 3000 }),
        );

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::FailedToSend);

        let mut order = Order::new(100, 101).unwrap();
        let event: OrderEvent = OrderEvent::new(
            101,
            1,
            1,
            OrderEventKind::OrderFailedToSend(SendFailureReason::SerializationFailed {
                field: "quantity",
            }),
        );

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::FailedToSend);
    }

    #[test]
    fn submitted_to_accepted() {
        let mut order = Order::new(100, 101).unwrap();
        let event: OrderEvent = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::Accepted);
    }

    #[test]
    fn submitted_to_rejectedbyexchange() {
        let reasons = [
            ExchangeRejectionReason::InsufficientMargin { required: 101 },
            ExchangeRejectionReason::InvalidPrice { price: 0 },
            ExchangeRejectionReason::Unknown,
        ];

        for reason in reasons {
            let mut order = Order::new(100, 101).unwrap();
            let event: OrderEvent = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

            order.apply_event(&event).unwrap();

            let event: OrderEvent =
                OrderEvent::new(101, 2, 1, OrderEventKind::OrderRejectedByExchange(reason));
            order.apply_event(&event).unwrap();

            assert_eq!(order.status, OrderStatus::RejectedByExchange, "{reason:?}");
        }
    }

    #[test]
    fn accepted_order_receiving_fill() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            3,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 30,
            },
        );

        order.apply_event(&event).unwrap();

        assert_eq!(order.filled_quantity, 30);
        assert_eq!(order.status, OrderStatus::PartiallyFilled);
        assert_eq!(order.trades.get(&42), Some(&30));
        assert_eq!(order.trades.len(), 1);
    }

    #[test]
    fn partial_fill_order_applying_two_distinct_fill() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            3,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 30,
            },
        );

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            4,
            1,
            OrderEventKind::Fill {
                trade_id: 43,
                quantity: 70,
            },
        );

        order.apply_event(&event).unwrap();

        assert_eq!(order.filled_quantity, 100);
        assert_eq!(order.status, OrderStatus::Filled);
        assert_eq!(order.trades.get(&42), Some(&30));
        assert_eq!(order.trades.get(&43), Some(&70));

        assert_eq!(order.trades.len(), 2);
    }

    #[test]
    fn duplicate_fill_to_apply_fill() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            3,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 100,
            },
        );

        order.apply_event(&event).unwrap();

        let mut snapshot = order.clone();

        let event: OrderEvent = OrderEvent::new(
            101,
            4,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 100,
            },
        );

        snapshot.apply_event(&event).unwrap();

        assert_eq!(order, snapshot);
        assert_eq!(order.filled_quantity, 100);
    }

    #[test]
    fn conflicting_fill_after_completion() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            3,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 100,
            },
        );

        order.apply_event(&event).unwrap();

        let mut snapshot = order.clone();

        let event: OrderEvent = OrderEvent::new(
            101,
            4,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 70,
            },
        );

        let result = snapshot.apply_event(&event);

        assert_eq!(order, snapshot);
        assert_eq!(result, Err(OrderError::ConflictingOrder));
    }

    #[test]
    fn new_trade_after_completion() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            3,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 100,
            },
        );

        order.apply_event(&event).unwrap();

        let mut snapshot = order.clone();

        let event: OrderEvent = OrderEvent::new(
            101,
            4,
            1,
            OrderEventKind::Fill {
                trade_id: 43,
                quantity: 1,
            },
        );

        let result = snapshot.apply_event(&event);

        assert_eq!(order, snapshot);
        assert_eq!(result, Err(OrderError::OverFill));
    }

    #[test]
    fn fill_arriving_before_acceptance() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            2,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 30,
            },
        );

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::PartiallyFilled);
        assert_eq!(order.filled_quantity, 30);
        assert_eq!(order.trades.get(&42), Some(&30));
    }

    #[test]
    fn partialfill_delay_acceptance_handle() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            2,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 30,
            },
        );

        order.apply_event(&event).unwrap();

        let mut snapshot = order.clone();

        let event = OrderEvent::new(101, 3, 1, OrderEventKind::OrderAccepted);

        snapshot.apply_event(&event).unwrap();

        assert_eq!(order, snapshot);
        assert_eq!(order.status, OrderStatus::PartiallyFilled);
        assert_eq!(order.filled_quantity, 30);
        assert_eq!(order.trades.get(&42), Some(&30));
    }

    #[test]
    fn filled_delay_acceptance_handle() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            2,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 100,
            },
        );

        order.apply_event(&event).unwrap();

        let mut snapshot = order.clone();

        let event = OrderEvent::new(101, 3, 1, OrderEventKind::OrderAccepted);

        snapshot.apply_event(&event).unwrap();

        assert_eq!(order, snapshot);
        assert_eq!(order.status, OrderStatus::Filled);
        assert_eq!(order.filled_quantity, 100);
        assert_eq!(order.trades.get(&42), Some(&100));
    }

    #[test]
    fn accepted_order_receive_cancellation() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 3, 1, OrderEventKind::CancelRequested);

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::Accepted);
        assert_eq!(order.cancel_pending, true);
    }

    #[test]
    fn partiallyfilled_order_receive_cancellation() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            3,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 30,
            },
        );

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 4, 1, OrderEventKind::CancelRequested);

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::PartiallyFilled);
        assert_eq!(order.cancel_pending, true);
    }

    #[test]
    fn partiallyfilled_order_receive_after_cancellation() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 3, 1, OrderEventKind::CancelRequested);
        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            4,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 30,
            },
        );

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::PartiallyFilled);
        assert_eq!(order.cancel_pending, true);
        assert_eq!(order.filled_quantity, 30);
        assert_eq!(order.trades.get(&42), Some(&30));
    }

    #[test]
    fn partially_filled_ordered_canceled() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            3,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 30,
            },
        );

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 4, 1, OrderEventKind::CancelRequested);
        order.apply_event(&event).unwrap();

        assert!(order.cancel_pending);

        let event: OrderEvent = OrderEvent::new(101, 5, 1, OrderEventKind::OrderCanceled);

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::Canceled);
        assert_eq!(order.filled_quantity, 30);
        assert_eq!(order.trades.get(&42), Some(&30));
        assert_eq!(order.cancel_pending, false);
    }

    #[test]
    fn partially_filled_order_canceled_rejected() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            3,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 30,
            },
        );

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 4, 1, OrderEventKind::CancelRequested);
        order.apply_event(&event).unwrap();

        assert!(order.cancel_pending);

        let event: OrderEvent =
            OrderEvent::new(101, 5, 1, OrderEventKind::CancelRejected(OrderNotFound));

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::PartiallyFilled);
        assert_eq!(order.filled_quantity, 30);
        assert_eq!(order.trades.get(&42), Some(&30));
        assert_eq!(order.cancel_pending, false);
    }

    #[test]
    fn filled_order_canceled_requested() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            3,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 30,
            },
        );

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 4, 1, OrderEventKind::CancelRequested);
        order.apply_event(&event).unwrap();

        assert!(order.cancel_pending);

        let event: OrderEvent = OrderEvent::new(
            101,
            5,
            1,
            OrderEventKind::Fill {
                trade_id: 43,
                quantity: 70,
            },
        );

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::Filled);
        assert_eq!(order.filled_quantity, 100);
        assert_eq!(order.trades.get(&42), Some(&30));
        assert_eq!(order.trades.get(&43), Some(&70));
        assert_eq!(order.cancel_pending, true);

        let event: OrderEvent = OrderEvent::new(
            101,
            6,
            1,
            OrderEventKind::CancelRejected(CancelRejectionReason::OrderAlreadyFilled {
                filled_quantity: 100,
            }),
        );

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::Filled);
        assert_eq!(order.filled_quantity, 100);
        assert_eq!(order.trades.get(&42), Some(&30));
        assert_eq!(order.trades.get(&43), Some(&70));
        assert_eq!(order.cancel_pending, false);
    }

    #[test]
    fn accepted_canceled_rejected_with_zero_fills() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 3, 1, OrderEventKind::CancelRequested);
        order.apply_event(&event).unwrap();

        assert!(order.cancel_pending);

        let event: OrderEvent = OrderEvent::new(101, 4, 1, OrderEventKind::CancelRejected(Unknown));

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::Accepted);
        assert_eq!(order.filled_quantity, 0);
        assert_eq!(order.cancel_pending, false);
    }

    #[test]
    fn order_canceled_with_zero_fills() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 3, 1, OrderEventKind::CancelRequested);
        order.apply_event(&event).unwrap();

        assert!(order.cancel_pending);

        let event: OrderEvent = OrderEvent::new(101, 4, 1, OrderEventKind::OrderCanceled);

        order.apply_event(&event).unwrap();

        assert_eq!(order.status, OrderStatus::Canceled);
        assert_eq!(order.filled_quantity, 0);
        assert_eq!(order.cancel_pending, false);
    }

    #[test]
    fn request_cancel_twice_on_accepted() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let result = order.request_cancel();

        assert_eq!(result, Ok(true));
        assert!(!order.cancel_pending);
        let event: OrderEvent = OrderEvent::new(101, 3, 1, OrderEventKind::CancelRequested);

        order.apply_event(&event).unwrap();

        let result2 = order.request_cancel();

        assert_eq!(result2, Ok(false));

        assert_eq!(order.status, OrderStatus::Accepted);
        assert_eq!(order.cancel_pending, true);
    }

    #[test]
    fn request_cancel_twice_on_partially_filled() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event: OrderEvent = OrderEvent::new(
            101,
            3,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 30,
            },
        );

        order.apply_event(&event).unwrap();

        let result = order.request_cancel();

        assert_eq!(result, Ok(true));

        let event: OrderEvent = OrderEvent::new(101, 4, 1, OrderEventKind::CancelRequested);

        order.apply_event(&event).unwrap();

        let result2 = order.request_cancel();

        assert_eq!(result2, Ok(false));

        assert_eq!(order.status, OrderStatus::PartiallyFilled);
        assert_eq!(order.cancel_pending, true);
    }

    #[test]
    fn request_cancel_after_filled() {
        let mut order = Order::new(100, 101).unwrap();
        let event = OrderEvent::new(101, 1, 1, OrderEventKind::OrderSubmitted);

        order.apply_event(&event).unwrap();

        let event = OrderEvent::new(101, 2, 1, OrderEventKind::OrderAccepted);

        order.apply_event(&event).unwrap();

        let event = OrderEvent::new(
            101,
            3,
            1,
            OrderEventKind::Fill {
                trade_id: 42,
                quantity: 30,
            },
        );
        order.apply_event(&event).unwrap();

        let event = OrderEvent::new(
            101,
            4,
            1,
            OrderEventKind::Fill {
                trade_id: 43,
                quantity: 70,
            },
        );
        order.apply_event(&event).unwrap();

        let snapshot = order.clone();

        let result = order.request_cancel();

        assert_eq!(result, Err(InvalidTransition));
        assert_eq!(order, snapshot);
        assert_eq!(order.status, OrderStatus::Filled);
        assert_eq!(order.filled_quantity, 100);
        assert_eq!(order.trades.get(&42), Some(&30));
        assert_eq!(order.trades.get(&43), Some(&70));
        assert_eq!(order.trades.len(), 2);
    }
}
