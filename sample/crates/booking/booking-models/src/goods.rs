//! Goods: the table `booking_goods`.

use zeste::prelude::*;

/// Goods to carry.
#[derive(Debug, Clone, Model)]
#[model(table = "booking_goods")]
#[check(name = "booking_goods_weight_check", sql = "weight_kg > 0")]
pub struct Goods {
    pub id: GoodsId,
    #[column(max_length = 200)]
    pub description: String,
    pub weight_kg: i32,
    #[column(db_default = "false")]
    pub fragile: bool,
}
