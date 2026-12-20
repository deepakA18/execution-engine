use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderStatus {
    Initialised,
    Open,
    Filled,
    PartiallyFilled,
    Canceled,
    Accepted,
    Confirmed,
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
            status: OrderStatus::Open,
            cancel_pending:false,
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
}

#[cfg(test)]
mod tests {

    use std::assert_eq;

    use super::*;

    #[test]
    fn new_order_has_correct_initial_state() {
        let order = Order::new(100, 1).unwrap();

        assert_eq!(order.order_id, 1);
        assert!(order.trades.is_empty());
        assert_eq!(order.filled_quantity, 0);
        assert_eq!(order.total_quantity, 100);
        assert_eq!(order.status, OrderStatus::Open);
        assert_eq!(order.cancel_pending, false);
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
        let mut order: Order = Order::new(100, 1).unwrap();
        order.apply_fill(42, 30).unwrap();

        let before_conflicting_fill = order.clone();
        let result = order.apply_fill(42, 50);

        assert_eq!(order, before_conflicting_fill);
        assert_eq!(result, Err(OrderError::ConflictingOrder));
    }

    #[test]
    fn overfill() {
        let mut order: Order = Order::new(100, 1).unwrap();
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
}
