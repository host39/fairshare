//! Registry of application tables and what the `readonly` role may read from them.
//!
//! Register each table as domains are added so readonly grants stay in sync. `migrate` revokes
//! `SELECT` on every table, then grants it back only for tables listed here. `vapid_keys`, `quotas`
//! and `blobs` are left out: a private key, keys that hold email addresses, and receipt images.

/// A column the readonly role must not read, with the reason (for example a secret or token).
#[derive(Clone, Copy, Debug)]
pub struct OmittedColumn {
    pub name: &'static str,
    pub reason: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct TableDoc {
    pub name: &'static str,
    pub summary: &'static str,
    pub omitted_columns: &'static [OmittedColumn],
}

pub const SCHEMA_TABLES: &[TableDoc] = &[
    TableDoc {
        name: "people",
        summary: "Everyone in expenses: account, currency, time zone and notification switches",
        omitted_columns: &[
            OmittedColumn {
                name: "email",
                reason: "a person's email address",
            },
            OmittedColumn {
                name: "name",
                reason: "a person's name",
            },
        ],
    },
    TableDoc {
        name: "friendships",
        summary: "Pairs of people who added each other",
        omitted_columns: &[],
    },
    TableDoc {
        name: "groups",
        summary: "Groups with their kind, currency and default split",
        omitted_columns: &[
            OmittedColumn {
                name: "name",
                reason: "text people wrote",
            },
            OmittedColumn {
                name: "default_split",
                reason: "how people divide their costs",
            },
        ],
    },
    TableDoc {
        name: "group_members",
        summary: "Who belongs to each group, and who left when",
        omitted_columns: &[],
    },
    TableDoc {
        name: "group_invites",
        summary: "Invite links of groups and when they end",
        omitted_columns: &[OmittedColumn {
            name: "token_hash",
            reason: "proves an invite link",
        }],
    },
    TableDoc {
        name: "receipts",
        summary: "Uploaded receipt photos: who, when and size. The image is in the blob store",
        omitted_columns: &[OmittedColumn {
            name: "storage_key",
            reason: "where the image is",
        }],
    },
    TableDoc {
        name: "expenses",
        summary: "Expenses and payments: amounts, dates, split method and repetition",
        omitted_columns: &[
            OmittedColumn {
                name: "description",
                reason: "text people wrote",
            },
            OmittedColumn {
                name: "notes",
                reason: "text people wrote",
            },
            OmittedColumn {
                name: "items",
                reason: "text people wrote",
            },
        ],
    },
    TableDoc {
        name: "expense_shares",
        summary: "What each person paid and owes of an expense",
        omitted_columns: &[],
    },
    TableDoc {
        name: "comments",
        summary: "Comments on expenses: who and when",
        omitted_columns: &[OmittedColumn {
            name: "body",
            reason: "text people wrote",
        }],
    },
    TableDoc {
        name: "categories",
        summary: "Categories people made",
        omitted_columns: &[OmittedColumn {
            name: "name",
            reason: "text people wrote",
        }],
    },
    TableDoc {
        name: "activities",
        summary: "The feed: who did what, when, and who sees it",
        omitted_columns: &[OmittedColumn {
            name: "data",
            reason: "names and descriptions as they were",
        }],
    },
    TableDoc {
        name: "reminders",
        summary: "The latest reminder between two people about one group or everything",
        omitted_columns: &[],
    },
    TableDoc {
        name: "push_devices",
        summary: "Devices registered for push messages and their failures",
        omitted_columns: &[
            OmittedColumn {
                name: "endpoint",
                reason: "lets whoever knows it write to the device",
            },
            OmittedColumn {
                name: "key",
                reason: "encrypts messages to the device",
            },
            OmittedColumn {
                name: "secret",
                reason: "encrypts messages to the device",
            },
            OmittedColumn {
                name: "label",
                reason: "tells which devices a person has",
            },
        ],
    },
    TableDoc {
        name: "signup_settings",
        summary: "The signup mode an administrator chose",
        omitted_columns: &[OmittedColumn {
            name: "allowed",
            reason: "email addresses that may join",
        }],
    },
    TableDoc {
        name: "join_requests",
        summary: "Requests to join this server and their decision",
        omitted_columns: &[
            OmittedColumn {
                name: "email",
                reason: "a person's email address",
            },
            OmittedColumn {
                name: "name",
                reason: "a person's name",
            },
        ],
    },
    TableDoc {
        name: "sealed_spaces",
        summary: "Encrypted accounts and groups: how much they hold and how often it changed",
        omitted_columns: &[],
    },
    TableDoc {
        name: "sealed_records",
        summary: "Encrypted records: who changed them and when",
        omitted_columns: &[OmittedColumn {
            name: "sealed",
            reason: "encrypted, so of no use here",
        }],
    },
    TableDoc {
        name: "sealed_files",
        summary: "Encrypted files and their size",
        omitted_columns: &[OmittedColumn {
            name: "storage_key",
            reason: "where the file is kept",
        }],
    },
    TableDoc {
        name: "sealed_members",
        summary: "Who said yes to an encrypted group",
        omitted_columns: &[],
    },
    TableDoc {
        name: "sealed_invitations",
        summary: "Links to encrypted groups and when they end",
        omitted_columns: &[OmittedColumn {
            name: "token_hash",
            reason: "identifies the link",
        }],
    },
    TableDoc {
        name: "exchange_rates",
        summary: "The latest exchange rates",
        omitted_columns: &[],
    },
];
