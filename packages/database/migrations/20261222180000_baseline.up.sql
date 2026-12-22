-- Everyone who can take part in expenses. RSAuth owns accounts and sessions (the `auth` schema).
-- Someone without an account was invited by email, or is known only by name.
CREATE TABLE people (
  created_at       timestamptz NOT NULL,
  updated_at       timestamptz NOT NULL,
  id               uuid        PRIMARY KEY,
  account_id       uuid        UNIQUE REFERENCES auth.users (id) ON DELETE SET NULL,
  created_by       uuid        REFERENCES people (id),
  gravatar         boolean     NOT NULL,
  is_encrypted     boolean     NOT NULL,
  email            text        UNIQUE CHECK (email = lower(email)),
  name             text        NOT NULL,
  default_currency text        NOT NULL CHECK (default_currency ~ '^[A-Z]{3}$'),
  avatar_color     text        NOT NULL,
  timezone         text        NOT NULL,
  notifications    jsonb       NOT NULL
);
CREATE INDEX people_placeholders_idx ON people (created_by)
  WHERE account_id IS NULL AND email IS NULL;

-- A deleted account takes the email address with it. The name stays, because other people's
-- expenses need it.
CREATE FUNCTION forget_email() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  NEW.email := NULL;
  NEW.gravatar := false;
  RETURN NEW;
END
$$;
CREATE TRIGGER people_forget_email BEFORE UPDATE OF account_id ON people
  FOR EACH ROW WHEN (OLD.account_id IS NOT NULL AND NEW.account_id IS NULL)
  EXECUTE FUNCTION forget_email();

CREATE TABLE friendships (
  created_at timestamptz NOT NULL DEFAULT now(),
  person_a   uuid        NOT NULL REFERENCES people (id),
  person_b   uuid        NOT NULL REFERENCES people (id),
  PRIMARY KEY (person_a, person_b),
  CHECK (person_a < person_b)
);
CREATE INDEX friendships_person_b_idx ON friendships (person_b);

CREATE TABLE groups (
  created_at       timestamptz NOT NULL,
  updated_at       timestamptz NOT NULL,
  archived_at      timestamptz,
  id               uuid        PRIMARY KEY,
  created_by       uuid        NOT NULL REFERENCES people (id),
  simplify_debts   boolean     NOT NULL,
  name             text        NOT NULL,
  kind             text        NOT NULL CHECK (kind IN ('home', 'trip', 'couple', 'other')),
  default_currency text        NOT NULL CHECK (default_currency ~ '^[A-Z]{3}$'),
  emoji            text        NOT NULL,
  color            text        NOT NULL,
  default_split    jsonb
);

CREATE TABLE group_members (
  joined_at timestamptz NOT NULL,
  left_at   timestamptz,
  group_id  uuid        NOT NULL REFERENCES groups (id) ON DELETE CASCADE,
  person_id uuid        NOT NULL REFERENCES people (id),
  PRIMARY KEY (group_id, person_id)
);
CREATE INDEX group_members_person_idx ON group_members (person_id) WHERE left_at IS NULL;

CREATE TABLE group_invites (
  created_at timestamptz NOT NULL,
  expires_at timestamptz NOT NULL,
  id         uuid        PRIMARY KEY,
  group_id   uuid        NOT NULL REFERENCES groups (id) ON DELETE CASCADE,
  created_by uuid        NOT NULL REFERENCES people (id),
  token_hash bytea       NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32)
);
CREATE INDEX group_invites_group_idx ON group_invites (group_id, created_at DESC);

CREATE TABLE receipts (
  created_at   timestamptz NOT NULL,
  size         bigint      NOT NULL CHECK (size >= 0),
  id           uuid        PRIMARY KEY,
  uploaded_by  uuid        NOT NULL REFERENCES people (id),
  content_type text        NOT NULL,
  storage_key  text        NOT NULL
);
CREATE INDEX receipts_uploader_idx ON receipts (uploaded_by);
CREATE INDEX receipts_created_idx ON receipts (created_at);

CREATE TABLE expenses (
  created_at  timestamptz NOT NULL,
  updated_at  timestamptz NOT NULL,
  deleted_at  timestamptz,
  total       bigint      NOT NULL CHECK (total > 0),
  tax         bigint      NOT NULL CHECK (tax >= 0),
  tip         bigint      NOT NULL CHECK (tip >= 0),
  date        date        NOT NULL,
  next_date   date,
  anchor_day  integer     CHECK (anchor_day BETWEEN 1 AND 31),
  id          uuid        PRIMARY KEY,
  group_id    uuid        REFERENCES groups (id) ON DELETE CASCADE,
  receipt_id  uuid        REFERENCES receipts (id),
  created_by  uuid        NOT NULL REFERENCES people (id),
  updated_by  uuid        NOT NULL REFERENCES people (id),
  kind        text        NOT NULL CHECK (kind IN ('expense', 'payment')),
  description text        NOT NULL,
  category    text        NOT NULL,
  currency    text        NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
  notes       text        NOT NULL,
  method      text        NOT NULL
              CHECK (method IN ('equal', 'exact', 'percent', 'shares', 'adjustment', 'itemized')),
  recurrence  text        NOT NULL
              CHECK (recurrence IN ('none', 'weekly', 'biweekly', 'monthly', 'yearly')),
  items       jsonb       NOT NULL,
  CONSTRAINT expenses_series_check CHECK (
    (recurrence = 'none') = (next_date IS NULL) AND (recurrence = 'none') = (anchor_day IS NULL)
  )
);
CREATE INDEX expenses_group_idx ON expenses (group_id, date DESC) WHERE deleted_at IS NULL;
CREATE INDEX expenses_due_idx ON expenses (next_date)
  WHERE deleted_at IS NULL AND recurrence <> 'none';
CREATE INDEX expenses_receipt_idx ON expenses (receipt_id) WHERE receipt_id IS NOT NULL;
CREATE INDEX expenses_custom_category_idx ON expenses (category) WHERE category LIKE 'custom.%';

CREATE TABLE expense_shares (
  paid       bigint NOT NULL CHECK (paid >= 0),
  owed       bigint NOT NULL CHECK (owed >= 0),
  expense_id uuid   NOT NULL REFERENCES expenses (id) ON DELETE CASCADE,
  person_id  uuid   NOT NULL REFERENCES people (id),
  value      text   NOT NULL,
  PRIMARY KEY (expense_id, person_id)
);
CREATE INDEX expense_shares_person_idx ON expense_shares (person_id);

CREATE TABLE comments (
  created_at timestamptz NOT NULL,
  id         uuid        PRIMARY KEY,
  expense_id uuid        NOT NULL REFERENCES expenses (id) ON DELETE CASCADE,
  person_id  uuid        NOT NULL REFERENCES people (id),
  body       text        NOT NULL
);
CREATE INDEX comments_expense_idx ON comments (expense_id, created_at);

CREATE TABLE categories (
  created_at timestamptz NOT NULL,
  updated_at timestamptz NOT NULL,
  deleted_at timestamptz,
  owner_id   uuid        NOT NULL REFERENCES people (id),
  id         text        PRIMARY KEY CHECK (id LIKE 'custom.%'),
  name       text        NOT NULL,
  icon       text        NOT NULL,
  group_name text        NOT NULL
);
CREATE INDEX categories_owner_idx ON categories (owner_id) WHERE deleted_at IS NULL;

-- The feed. `involved` is everyone who sees an entry.
CREATE TABLE activities (
  created_at timestamptz NOT NULL,
  id         uuid        PRIMARY KEY,
  actor_id   uuid        NOT NULL REFERENCES people (id),
  group_id   uuid        REFERENCES groups (id) ON DELETE CASCADE,
  expense_id uuid        REFERENCES expenses (id) ON DELETE CASCADE,
  kind       text        NOT NULL,
  involved   uuid[]      NOT NULL,
  data       jsonb       NOT NULL
);
CREATE INDEX activities_involved_idx ON activities USING gin (involved);
CREATE INDEX activities_created_idx ON activities (created_at DESC);
CREATE INDEX activities_group_idx ON activities (group_id, created_at DESC);
CREATE INDEX activities_expense_idx ON activities (expense_id) WHERE expense_id IS NOT NULL;

-- The latest reminder between two people about one group, or about everything.
CREATE TABLE reminders (
  sent_at  timestamptz NOT NULL,
  id       uuid        PRIMARY KEY,
  from_id  uuid        NOT NULL REFERENCES people (id),
  to_id    uuid        NOT NULL REFERENCES people (id),
  group_id uuid        REFERENCES groups (id) ON DELETE CASCADE,
  CONSTRAINT reminders_scope_key UNIQUE NULLS NOT DISTINCT (from_id, to_id, group_id)
);

-- A device goes with the session that registered it.
CREATE TABLE push_devices (
  created_at      timestamptz NOT NULL,
  last_success_at timestamptz,
  failures        integer     NOT NULL,
  id              uuid        PRIMARY KEY,
  person_id       uuid        NOT NULL REFERENCES people (id),
  session_id      uuid        NOT NULL REFERENCES auth.sessions (id) ON DELETE CASCADE,
  platform        text        NOT NULL CHECK (platform IN ('web', 'unifiedpush')),
  endpoint        text        NOT NULL UNIQUE,
  key             bytea       NOT NULL,
  secret          bytea       NOT NULL,
  label           text        NOT NULL
);
CREATE INDEX push_devices_person_idx ON push_devices (person_id, created_at DESC);
CREATE INDEX push_devices_session_idx ON push_devices (session_id);

-- The server's own Web Push key, made at the first start when the host sets none.
CREATE TABLE vapid_keys (
  id          boolean PRIMARY KEY DEFAULT true CHECK (id),
  private_key bytea   NOT NULL
);

-- The policy an administrator chose. Without a row the host's settings apply.
CREATE TABLE signup_settings (
  updated_at timestamptz NOT NULL,
  updated_by uuid        NOT NULL REFERENCES people (id),
  id         boolean     PRIMARY KEY DEFAULT true CHECK (id),
  mode       text        NOT NULL CHECK (mode IN ('open', 'invite', 'approval', 'closed')),
  allowed    text[]      NOT NULL
);

CREATE TABLE join_requests (
  requested_at timestamptz NOT NULL,
  decided_at   timestamptz,
  id           uuid        PRIMARY KEY,
  account_id   uuid        NOT NULL UNIQUE REFERENCES auth.users (id) ON DELETE CASCADE,
  decided_by   uuid        REFERENCES people (id),
  email        text        NOT NULL,
  name         text        NOT NULL,
  status       text        NOT NULL CHECK (status IN ('pending', 'approved', 'declined')),
  CONSTRAINT join_requests_decided_check CHECK ((decided_at IS NULL) = (decided_by IS NULL))
);
CREATE INDEX join_requests_status_idx ON join_requests (status, requested_at);

-- Someone whose account is encrypted has nothing readable here. The services refuse it with a
-- message; this also stops a request that was on its way while the account was being encrypted.
CREATE FUNCTION refuse_encrypted() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
  owner uuid := to_jsonb(NEW) ->> TG_ARGV[0];
BEGIN
  PERFORM 1 FROM people WHERE id = owner FOR KEY SHARE;
  IF EXISTS (SELECT 1 FROM people WHERE id = owner AND is_encrypted) THEN
    RAISE check_violation USING MESSAGE = 'the account is encrypted';
  END IF;
  RETURN NEW;
END
$$;
CREATE TRIGGER friendships_encrypted_a BEFORE INSERT ON friendships
  FOR EACH ROW EXECUTE FUNCTION refuse_encrypted('person_a');
CREATE TRIGGER friendships_encrypted_b BEFORE INSERT ON friendships
  FOR EACH ROW EXECUTE FUNCTION refuse_encrypted('person_b');
CREATE TRIGGER group_members_encrypted BEFORE INSERT ON group_members
  FOR EACH ROW EXECUTE FUNCTION refuse_encrypted('person_id');
CREATE TRIGGER expense_shares_encrypted BEFORE INSERT ON expense_shares
  FOR EACH ROW EXECUTE FUNCTION refuse_encrypted('person_id');
CREATE TRIGGER comments_encrypted BEFORE INSERT ON comments
  FOR EACH ROW EXECUTE FUNCTION refuse_encrypted('person_id');
CREATE TRIGGER categories_encrypted BEFORE INSERT ON categories
  FOR EACH ROW EXECUTE FUNCTION refuse_encrypted('owner_id');

-- Encrypted records that share one key: an account's own, whose space has the account's id, or a
-- group's, whose space has the id of its key group in the `auth` schema.
CREATE TABLE sealed_spaces (
  created_at timestamptz NOT NULL,
  revision   bigint      NOT NULL,
  records    bigint      NOT NULL,
  size       bigint      NOT NULL,
  id         uuid        PRIMARY KEY,
  account_id uuid        UNIQUE REFERENCES auth.users (id) ON DELETE CASCADE,
  CONSTRAINT sealed_spaces_own_check CHECK (account_id = id)
);

-- `sealed` is NULL once a record is deleted.
CREATE TABLE sealed_records (
  updated_at timestamptz NOT NULL,
  version    bigint      NOT NULL,
  revision   bigint      NOT NULL,
  space_id   uuid        NOT NULL REFERENCES sealed_spaces (id) ON DELETE CASCADE,
  id         uuid        NOT NULL,
  author_id  uuid        REFERENCES auth.users (id) ON DELETE SET NULL,
  kid        text        NOT NULL,
  sealed     text,
  PRIMARY KEY (space_id, id)
);
CREATE UNIQUE INDEX sealed_records_revision_idx ON sealed_records (space_id, revision);
CREATE INDEX sealed_records_author_idx ON sealed_records (author_id);

-- A file outlives its space until the clean-up has removed what it names.
CREATE TABLE sealed_files (
  created_at  timestamptz NOT NULL,
  size        bigint      NOT NULL,
  id          uuid        PRIMARY KEY,
  space_id    uuid        REFERENCES sealed_spaces (id) ON DELETE SET NULL,
  storage_key text        NOT NULL
);
CREATE INDEX sealed_files_space_idx ON sealed_files (space_id);

-- Who said yes to a group. Who has its key is in the `auth` schema.
CREATE TABLE sealed_members (
  joined_at  timestamptz NOT NULL,
  space_id   uuid        NOT NULL REFERENCES sealed_spaces (id) ON DELETE CASCADE,
  account_id uuid        NOT NULL REFERENCES auth.users (id) ON DELETE CASCADE,
  PRIMARY KEY (space_id, account_id)
);
CREATE INDEX sealed_members_account_idx ON sealed_members (account_id);

CREATE TABLE sealed_invitations (
  created_at timestamptz NOT NULL,
  expires_at timestamptz NOT NULL,
  space_id   uuid        NOT NULL REFERENCES sealed_spaces (id) ON DELETE CASCADE,
  created_by uuid        NOT NULL REFERENCES auth.users (id) ON DELETE CASCADE,
  token_hash bytea       NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
  PRIMARY KEY (space_id, created_by)
);
CREATE INDEX sealed_invitations_creator_idx ON sealed_invitations (created_by);

CREATE TABLE exchange_rates (
  published_at timestamptz NOT NULL,
  fetched_at   timestamptz NOT NULL,
  id           boolean     PRIMARY KEY DEFAULT true CHECK (id),
  base         text        NOT NULL,
  rates        jsonb       NOT NULL
);

-- How much of a limit was used in its window.
CREATE TABLE quotas (
  ends_at timestamptz NOT NULL,
  used    integer     NOT NULL,
  key     text        PRIMARY KEY
);
CREATE INDEX quotas_ends_idx ON quotas (ends_at);

-- Receipt images, when the host keeps them in the database.
CREATE TABLE blobs (
  key  text  PRIMARY KEY,
  data bytea NOT NULL
);
