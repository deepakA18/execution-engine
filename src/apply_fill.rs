use std::{collections::HashMap, hash::Hash, todo};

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
pub enum OrderError{
    OverFill,
    UnderFill,
    ConflictingOrder,
    TradeIdAlreadyExists,
    InvalidOrder
}




impl Order{
    pub fn new( total_quantity: u64, order_id: u32) -> Result<Self, OrderError> {
        if total_quantity == 0 {
            return Err(OrderError::InvalidOrder)
        }
       Ok(Order { order_id, trades: HashMap::new(), filled_quantity:0, total_quantity, status: OrderStatus::Open }) 

    }

    pub fn apply_fill(&mut self,trade_id:u32, incoming_quantity: u64) -> Result<(), OrderError> {
       if self.filled_quantity > self.total_quantity{
        return Err(OrderError::OverFill)
       }
       match self.trades.get(&trade_id){
        Some(&existing_quantity) => {
            if existing_quantity == incoming_quantity {
                return Ok(()) //ignore duplicate trade
            }
            else {
                return Err(OrderError::ConflictingOrder) //same trade id different quantity conflicting order
            }

        }
        None => {
                self.trades.insert(trade_id, incoming_quantity); //if new trade_id insert in hashmap
        }
        
       
       }
       Ok(())    
       
}
}



