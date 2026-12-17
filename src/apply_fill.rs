use std::{collections::HashMap, todo};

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
    trade_id: u32,
    quantity: u64,
    status: OrderStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderError{
    OverFill,
    UnderFill,
    ConflictOrder,
    TradeIdAlreadyExists,
    InvalidOrder
}




impl Order{
    pub fn new(order_id: u32, trade_id: u32, quantity: u64) -> Result<Self, OrderError> {
        if quantity == 0{
            return Err(OrderError::InvalidOrder);
        }
       Ok(Order { order_id, trade_id, quantity, status: OrderStatus::Open }) 

    }

    pub fn apply_fill(trade_id: u32, quantity: u64) -> Result<(), OrderError> {
        if quantity == 0{
            return Err(OrderError::InvalidOrder)
        } 
    todo!()
}
}



