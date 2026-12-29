//! Operator: the table `network_operator`.

use zeste::prelude::*;

/// An operator of trains, keyed by its code, which the code gives.
#[derive(Debug, Clone, Model)]
#[model(table = "network_operator", pk = "code", manual_key, prefix = "oper", key = String)]
pub struct Operator {
    #[column(max_length = 10)]
    pub code: OperatorId,
    #[column(max_length = 100)]
    pub name: String,
}
