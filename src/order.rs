use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderStatus {
    Open,
    Filled,
    PartiallyFilled,
    Canceled,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Order {
    order_id: u32,
    trades: HashMap<u32, u64>,
    filled_quantity: u64,
    total_quantity: u64,
    status: OrderStatus,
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
