//! Reply: the table `network_reply`.

use crate::{Note, NoteId};
use zeste::prelude::*;

/// An answer to a note: its key is an integer, its note's a UUID.
#[derive(Debug, Clone, Model)]
#[model(table = "network_reply", prefix = "rep")]
pub struct Reply {
    pub id: ReplyId,
    #[fk(Note, on_delete = cascade)]
    pub note_id: NoteId,
    #[column(max_length = 200)]
    pub text: String,
}
