import 'package:sembast/sembast.dart';
import 'package:uuid/uuid.dart';

import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/config/local_config.dart';
import 'package:splitspends_ledger/ledger.dart';
import 'package:splitspends/core/models/balance.dart';
import 'package:splitspends/core/models/json.dart';
import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/core/storage/local_db.dart';

/// How a profile is stored on this device: everything [Me.fromJson] reads
/// back, including the private settings [User.toJson] leaves out.
JsonMap profileRecord(Me me) => {
  ...me.toJson(),
  'timezone': me.timezone,
  'notifications': me.notifications.toJson(),
  'gravatar': me.gravatar,
  'role': me.role,
  'accountId': me.accountId,
  'encrypted': me.encrypted,
};

/// Shared access to the on-device ledger. Records are stored in the same
/// shape the API returns, so feature models parse them unchanged:
///
/// * person: `{ id, name, email?, avatarColor?, createdAt }`
/// * group: `{ id, name, kind, defaultCurrency, simplifyDebts, emoji, color,
///   archived, memberIds, defaultSplit?, createdAt, updatedAt }` (the
///   stored default split; views drop it once it no longer matches)
/// * expense: the API `Expense` minus caller-specific fields, plus `nextDate`
///   and `anchorDay` (the day of the month a recurring series falls on)
/// * activity: `{ id, kind, actorId, groupId, expenseId, data, involved,
///   createdAt }`
class LocalLedger {
  LocalLedger(this._open, {DateTime Function()? clock, this.sealed = false})
    : _clock = clock ?? DateTime.now;

  /// Whether these are the records of an encrypted account, which sync
  /// through a server and can be shared. Otherwise they stay on the device.
  final bool sealed;

  final Future<Database> Function() _open;
  final DateTime Function() _clock;

  static const _uuid = Uuid();
  static int _seq = 0;

  Future<Database> get db => _open();

  String newId() => _uuid.v4();

  DateTime now() => _clock().toUtc();

  String stamp() => now().toIso8601String();

  DateTime today() {
    final n = _clock();
    return DateTime.utc(n.year, n.month, n.day);
  }

  Set<String> get currencies => {
    for (final c in localConfig.currencies) c.code,
  };

  Set<String> get categories => {for (final c in localConfig.categories) c.id};

  /// Custom category records, deleted ones included.
  Future<List<JsonMap>> customCategories([DatabaseClient? client]) async => [
    for (final r in await Stores.categories.find(client ?? await db)) r.value,
  ];

  /// Categories a new expense may use: the built-ins and your live custom
  /// ones, plus [kept] (the category an edited expense already has), like
  /// the server.
  Future<Set<String>> usableCategories(
    DatabaseClient client, {
    String? kept,
  }) async => {
    ...categories,
    for (final c in await customCategories(client))
      if (c['deleted'] != true && c['shared'] != true) c['id'] as String,
    ?kept,
  };

  // ------------------------------------------------------------------ people

  Future<Me> me([DatabaseClient? client]) async {
    final raw = await Stores.meta.record('profile').get(client ?? await db);
    if (raw == null) {
      throw const ApiError.needsServer('Set up on-device mode first.');
    }
    return Me.fromJson(raw as JsonMap);
  }

  Future<Map<String, JsonMap>> people([DatabaseClient? client]) async {
    final records = await Stores.people.find(client ?? await db);
    return {for (final r in records) r.key: r.value};
  }

  /// Everyone by id, including you, as API-shaped user maps.
  Future<Map<String, JsonMap>> directory([DatabaseClient? client]) async {
    final c = client ?? await db;
    final me = await this.me(c);
    final others = await people(c);
    return {
      for (final e in others.entries) e.key: personJson(e.value, me),
      me.id: {...me.toJson(), 'status': 'active'},
    };
  }

  JsonMap personJson(JsonMap person, Me me) => {
    'id': person['id'],
    'name': person['name'] ?? '',
    'email': person['email'],
    'avatarColor': person['avatarColor'],
    'defaultCurrency': me.defaultCurrency,
    // In an encrypted group, people without an account were added by name.
    'status': sealed && person['account'] != true ? 'placeholder' : 'active',
  };

  /// Finds a person by email (case-insensitive) or creates one. Names are
  /// not unique: a name-only add always creates a new person.
  Future<String> ensurePerson(
    DatabaseClient client, {
    String? email,
    String? name,
  }) async {
    final mail = email?.trim().toLowerCase();
    final label = name?.trim();
    if ((mail == null || mail.isEmpty) && (label == null || label.isEmpty)) {
      throw const ApiError.validation('name', 'Enter a name or an email.');
    }
    final me = await this.me(client);
    if (mail != null && mail.isNotEmpty) {
      if (me.email?.toLowerCase() == mail) return me.id;
      final found = await Stores.people.findFirst(
        client,
        finder: Finder(filter: Filter.equals('email', mail)),
      );
      if (found != null) return found.key;
    }
    final id = newId();
    await Stores.people.record(id).put(client, {
      'id': id,
      'name': (label == null || label.isEmpty) ? mail!.split('@').first : label,
      'email': (mail == null || mail.isEmpty) ? null : mail,
      'createdAt': stamp(),
    });
    return id;
  }

  // ------------------------------------------------------------- groups etc.

  Future<List<JsonMap>> groups([DatabaseClient? client]) async =>
      (await Stores.groups.find(client ?? await db))
          .map((r) => r.value)
          .toList();

  Future<JsonMap> group(String id, [DatabaseClient? client]) async {
    final g = await Stores.groups.record(id).get(client ?? await db);
    if (g == null) throw ApiError.notFound('Group');
    return g;
  }

  Future<List<JsonMap>> expenses([DatabaseClient? client]) async =>
      (await Stores.expenses.find(client ?? await db))
          .map((r) => r.value)
          .toList();

  static List<String> memberIds(JsonMap group) =>
      ((group['memberIds'] as List?) ?? const []).cast<String>();

  static bool isDeleted(JsonMap expense) => expense['deleted'] == true;

  static LedgerEntry entry(JsonMap e) => LedgerEntry(
    groupId: e['groupId'] as String?,
    currency: e['currency'] as String,
    shares: [
      for (final s in (e['shares'] as List).cast<JsonMap>())
        LedgerShare(s['userId'] as String, s['paid'] as int, s['owed'] as int),
    ],
  );

  static bool involves(JsonMap e, String userId) =>
      (e['shares'] as List).cast<JsonMap>().any((s) => s['userId'] == userId);

  /// Live entries of one group.
  static List<LedgerEntry> groupEntries(
    List<JsonMap> expenses,
    String groupId,
  ) => [
    for (final e in expenses)
      if (e['groupId'] == groupId && !isDeleted(e)) entry(e),
  ];

  /// The caller's full balance sheet (friends, groups, totals).
  Future<Sheet> sheet([DatabaseClient? client]) async {
    final c = client ?? await db;
    final me = await this.me(c);
    final all = await expenses(c);
    final mine = [
      for (final g in await groups(c))
        if (memberIds(g).contains(me.id)) g,
    ];
    return sheetFor(
      me.id,
      groups: [
        for (final g in mine)
          LedgerGroup(
            g['id'] as String,
            g['name'] as String,
            simplified: g['simplifyDebts'] == true,
          ),
      ],
      groupEntries: {
        for (final g in mine)
          g['id'] as String: groupEntries(all, g['id'] as String),
      },
      nonGroup: [
        for (final e in all)
          if (e['groupId'] == null && !isDeleted(e) && involves(e, me.id))
            entry(e),
      ],
    );
  }

  static List<JsonMap> balancesJson(Balances b) => [
    for (final e in b.listed())
      Balance(currency: e.key, amount: e.value).toJson(),
  ];

  // ---------------------------------------------------------------- activity

  Future<void> record(
    DatabaseClient client,
    String kind, {
    String? groupId,
    String? expenseId,
    Map<String, Object?> data = const {},
    Iterable<String> involved = const [],
    String? as,
  }) async {
    final me = await this.me(client);
    final id = as ?? newId();
    await Stores.activity.record(id).put(client, {
      'id': id,
      'kind': kind,
      'actorId': me.id,
      'groupId': groupId,
      'expenseId': expenseId,
      'data': data,
      'involved': {me.id, ...involved}.toList(),
      'createdAt': stamp(),
      // Orders events recorded within the same instant.
      'seq': DateTime.now().microsecondsSinceEpoch * 1000 + (_seq++ % 1000),
    });
  }

  // --------------------------------------------------------------- recurring

  /// Creates due copies of recurring expenses, like the server's
  /// RunRecurring: the schedule moves to the newest copy, a series that fell
  /// behind books at most [catchUp] occurrences, and a group series stops
  /// once someone in it has left the group. Returns how many copies were
  /// made.
  ///
  /// The ids of copies follow from the series' secret seed, so devices of an
  /// encrypted group that book the same day make one copy.
  Future<int> runRecurring() async {
    final database = await db;
    var created = 0;
    // Each pass mirrors one server run; repeat until nothing is due.
    for (var pass = 0; pass < 120; pass++) {
      final items = [
        for (final e in await expenses(database)) _RecurringRecord(e),
      ];
      final steps = dueSteps(items, today());
      if (steps.isEmpty) break;
      await database.transaction((txn) async {
        for (final step in steps) {
          final src = step.source.raw;
          final at = stamp();
          await Stores.expenses.record(src['id'] as String).put(txn, {
            ...src,
            'recurrence': 'none',
            'nextDate': null,
            'anchorDay': null,
            'updatedAt': at,
          });
          final groupId = src['groupId'] as String?;
          // People in an expense outside groups are never removed on the
          // device, so only group membership can end a series.
          if (groupId != null) {
            final g = await Stores.groups.record(groupId).get(txn);
            final members = g == null ? const <String>{} : memberIds(g).toSet();
            final involved = [
              for (final s in (src['shares'] as List).cast<JsonMap>())
                s['userId'] as String,
            ];
            if (!members.containsAll(involved)) {
              await record(
                txn,
                'expense.stopped',
                groupId: groupId,
                expenseId: src['id'] as String,
                data: {
                  'description': src['description'],
                  'amount': src['total'],
                  'currency': src['currency'],
                  'groupName': g?['name'],
                },
              );
              continue;
            }
          }
          for (final (i, date) in step.copyDates.indexed) {
            final last = i == step.copyDates.length - 1;
            final seed = src['seriesSeed'] as String?;
            final day = formatDay(date);
            final copyId = seed == null ? newId() : _uuid.v5(seed, day);
            if (await Stores.expenses.record(copyId).exists(txn)) continue;
            final copy = {
              ...src,
              'id': copyId,
              'date': day,
              'recurrence': last ? src['recurrence'] : 'none',
              'nextDate': last ? formatDay(step.copyNext) : null,
              'anchorDay': last ? step.source.anchorDay : null,
              'createdAt': at,
              'updatedAt': at,
              'receiptId': null,
              'receiptKid': null,
            };
            await Stores.expenses.record(copy['id'] as String).put(txn, copy);
            await record(
              txn,
              'expense.created',
              as: seed == null ? null : _uuid.v5(seed, '$day activity'),
              groupId: groupId,
              expenseId: copyId,
              data: {
                'description': copy['description'],
                'amount': copy['total'],
                'currency': copy['currency'],
                'recurring': true,
              },
            );
            created++;
          }
        }
      });
    }
    return created;
  }
}

class _RecurringRecord implements Recurring {
  _RecurringRecord(this.raw);

  final JsonMap raw;

  @override
  String get recurrence => (raw['recurrence'] as String?) ?? 'none';

  @override
  DateTime? get nextDate {
    final v = raw['nextDate'] as String?;
    return v == null ? null : parseDay(v);
  }

  // Records saved before the day was stored continue on their own date's day.
  @override
  int? get anchorDay =>
      (raw['anchorDay'] as int?) ?? parseDay(raw['date'] as String? ?? '')?.day;

  @override
  bool get deleted => LocalLedger.isDeleted(raw);
}
