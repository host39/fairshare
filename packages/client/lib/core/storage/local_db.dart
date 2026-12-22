import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:sembast/sembast.dart';

import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/storage/db_factory.dart';

/// Store layout of the on-device database.
///
/// Local mode keeps its data in `meta`, `people`, `groups`, `expenses`,
/// `activity` and `categories` (records shaped like the API's). Connected
/// mode uses `cache` for offline reads and `outbox` for writes waiting to
/// sync. An encrypted account has a database of its own, with the stores
/// of local mode and `comments`, `files`, `spaces` and `shadows`.
abstract final class Stores {
  static final meta = StoreRef<String, Object?>('meta');
  static final people = stringMapStoreFactory.store('people');
  static final groups = stringMapStoreFactory.store('groups');
  static final expenses = stringMapStoreFactory.store('expenses');
  static final activity = stringMapStoreFactory.store('activity');

  /// Custom categories (ids are `custom.<uuid>`), each
  /// `{ id, name, icon, group, deleted, createdAt, updatedAt }`.
  static final categories = stringMapStoreFactory.store('categories');

  /// Encrypted accounts only: `{ id, expenseId, groupId, userId, body,
  /// createdAt }`.
  static final comments = stringMapStoreFactory.store('comments');

  /// Receipts waiting to be sent, `{ id, bytes }` with base64 bytes.
  static final files = stringMapStoreFactory.store('files');

  /// The sets of encrypted records this account takes part in, by the id the
  /// server uses: `{ id, personal, cursor, epoch, group, change, kids }`.
  /// `group` is the group's key, `change` what creates it while the server
  /// does not know it yet. `kids` are the ids of the keys that a record may
  /// still arrive under, null until everything was read once.
  static final spaces = stringMapStoreFactory.store('spaces');

  /// The server's copy of each encrypted record as last seen, by space and
  /// record id: `{ space, id, type, key, version, edit, base, lost }`.
  /// `edit` counts the changes of the record inside its encryption, so an
  /// old copy is told from a new one. `lost` marks a record to read again
  /// from a server that went back to an earlier state.
  static final shadows = stringMapStoreFactory.store('shadows');

  static final cache = stringMapStoreFactory.store('cache');
  static final outbox = intMapStoreFactory.store('outbox');

  /// Stores that make up the on-device ledger (backup, import, wipe).
  static final ledger = [people, groups, expenses, activity, categories];
}

/// Version of the record shapes in the on-device database. Every release
/// so far wrote version 1 (sembast's default). When a stored shape changes,
/// raise it and add the step to [migrate].
const schemaVersion = 1;

/// Opens [path] with [factory] at [schemaVersion], migrating older data.
Future<Database> openVersioned(DatabaseFactory factory, String path) => factory
    .openDatabase(path, version: schemaVersion, onVersionChanged: migrate);

/// Brings records written at [from] up to [to] inside the open transaction.
/// A new database arrives with [from] 0 and needs no step.
Future<void> migrate(Database db, int from, int to) async {
  if (from > to) {
    throw const ApiError.conflict(
      'The data on this device was saved by a newer version of Split '
      'Spends. Update the app to open it.',
    );
  }
}

/// Opens the database once; tests override it with an in-memory one.
final databaseProvider = FutureProvider<Database>(
  (ref) => openAppDatabase('splitspends.db'),
);
