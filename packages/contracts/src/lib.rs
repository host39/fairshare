//! The JSON the API and its clients exchange: the Flutter apps and the MCP server read and write
//! these types, and the API documents them in OpenAPI (`utoipa::ToSchema`). `docs/API.md` describes
//! the routes.
//!
//! Fields are camelCase. Money is an integer in minor units of its currency, split values are
//! decimal text, dates are `YYYY-MM-DD` and times are RFC 3339. This crate must not depend on core,
//! database, or HTTP framework crates.

pub mod activity;
pub mod admission;
pub mod assist;
pub mod balances;
pub mod catalog;
pub mod envelopes;
pub mod error;
pub mod expenses;
pub mod friends;
pub mod groups;
pub mod health;
pub mod people;
pub mod push;
pub mod sealed;
pub mod stats;
pub mod transfer;

pub use crate::activity::ActivityResponse;
pub use crate::admission::{
    JoinInput, JoinRequestResponse, JoinResponse, JoinStatus, SignupSettingsInput,
    SignupSettingsResponse,
};
pub use crate::assist::{
    DraftInput, DraftResponse, DraftSplit, ReceiptResponse, ScanInput, ScanItem, ScanResponse,
};
pub use crate::balances::{Balance, Debt, MyBalances};
pub use crate::catalog::{
    CategoryEntry, CategoryInput, CategoryResponse, ConfigResponse, Currency,
};
pub use crate::envelopes::{DetailsResponse, ListResponse};
pub use crate::error::ErrorResponse;
pub use crate::expenses::{
    CommentInput, CommentResponse, ExpenseInput, ExpenseResponse, Item, Payer, PaymentInput,
    ReminderInput, ReminderResponse, Share, Split,
};
pub use crate::friends::{
    FriendDetailResponse, FriendGroup, FriendInvite, FriendResponse, Invitee,
};
pub use crate::groups::{
    DefaultSplit, GroupBalances, GroupCreate, GroupPatch, GroupResponse, InvitePreview,
    InviteResponse, MemberBalance,
};
pub use crate::health::{HealthResponse, ReadyResponse, RootResponse};
pub use crate::people::{
    MePatch, MeResponse, Notifications, NotificationsPatch, Switches, SwitchesPatch, UserResponse,
};
pub use crate::push::{PushDeviceInput, PushDeviceResponse, PushKeys, PushTestResponse};
pub use crate::sealed::{
    DecryptionInput, EncryptionBlocker, EncryptionInput, EncryptionResponse, SealedOutcome,
    SealedPage, SealedRecord, SealedSaved, SealedWrite, SealedWrites, SpaceInput, SpaceInvite,
    SpaceJoinInput, SpaceJoinResponse, SpaceMember, SpaceResponse,
};
pub use crate::stats::{CategoryAmount, MemberSpend, MonthAmount, StatsResponse};
pub use crate::transfer::{
    ImportCategory, ImportComment, ImportExpense, ImportGroup, ImportInput, ImportPerson,
    ImportResponse,
};
