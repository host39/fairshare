import 'package:sembast/sembast.dart';

import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends_ledger/ledger.dart';
import 'package:splitspends/core/models/json.dart';
import 'package:splitspends/core/paging/page_result.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/core/storage/local_ledger.dart';
import 'package:splitspends/features/expenses/domain/expense.dart';
import 'package:splitspends/features/expenses/domain/expenses_repository.dart';
import 'package:splitspends/features/expenses/domain/normalized.dart';

/// On-device expenses and payments, computed with the server's rules
/// (lib/core/ledger). Comments and receipts need an account to share them.
class LocalExpensesRepository implements ExpensesRepository {
  LocalExpensesRepository(this._ledger);

  final LocalLedger _ledger;

  static const _needsServer = ApiError.needsServer(
    'Comments are shared through a server. Connect to one to use them.',
  );

  Expense _view(JsonMap e, String meId, [int comments = 0]) => Expense.fromJson(
    {...e, 'commentCount': comments, 'myBalance': myBalance(e, meId)},
  );

  @override
  Future<PageResult<Expense>> list(
    ExpenseQuery query, {
    int limit = 50,
    int offset = 0,
  }) async {
    final db = await _ledger.db;
    final me = await _ledger.me(db);
    final memberOf = {
      for (final g in await _ledger.groups(db))
        if (LocalLedger.memberIds(g).contains(me.id)) g['id'] as String,
    };
    final q = query.q?.trim().toLowerCase();
    final matches =
        [
          for (final e in await _ledger.expenses(db))
            if (!LocalLedger.isDeleted(e) &&
                (memberOf.contains(e['groupId']) ||
                    LocalLedger.involves(e, me.id)) &&
                (query.groupId == null || e['groupId'] == query.groupId) &&
                (query.friendId == null ||
                    (LocalLedger.involves(e, me.id) &&
                        LocalLedger.involves(e, query.friendId!))) &&
                (query.category == null || e['category'] == query.category) &&
                (q == null ||
                    q.isEmpty ||
                    (e['description'] as String).toLowerCase().contains(q) ||
                    ((e['notes'] as String?) ?? '').toLowerCase().contains(q)))
              e,
        ]..sort((a, b) {
          final byDate = (b['date'] as String).compareTo(a['date'] as String);
          return byDate != 0
              ? byDate
              : (b['createdAt'] as String).compareTo(a['createdAt'] as String);
        });
    final comments = <Object?, int>{};
    for (final c in await Stores.comments.find(db)) {
      final id = c.value['expenseId'];
      comments[id] = (comments[id] ?? 0) + 1;
    }
    return PageResult(
      items: [
        for (final e in matches.skip(offset).take(limit))
          _view(e, me.id, comments[e['id']] ?? 0),
      ],
      total: matches.length,
    );
  }

  Future<JsonMap> _raw(DatabaseClient c, String id) async {
    final e = await Stores.expenses.record(id).get(c);
    if (e == null) throw ApiError.notFound('Expense');
    return e;
  }

  @override
  Future<Expense> get(String id) async {
    final db = await _ledger.db;
    final me = await _ledger.me(db);
    return _view(await _raw(db, id), me.id, (await _comments(db, id)).length);
  }

  Future<List<JsonMap>> _comments(DatabaseClient c, String id) async => [
    for (final r in await Stores.comments.find(
      c,
      finder: Finder(
        filter: Filter.equals('expenseId', id),
        sortOrders: [SortOrder('createdAt')],
      ),
    ))
      r.value,
  ];

  /// Validates [input] and builds the stored record (API Expense shape).
  Future<JsonMap> _build(
    DatabaseClient c,
    ExpenseInput input, {
    required String id,
    String kind = 'expense',
    JsonMap? existing,
  }) async {
    final me = await _ledger.me(c);
    final n = normalized(
      input,
      today: _ledger.today(),
      currencies: _ledger.currencies,
      categories: await _ledger.usableCategories(
        c,
        kept: existing?['category'] as String?,
      ),
    );
    final involved = {for (final s in n.shares) s.userId};
    // The group of an expense cannot change, so an edit is checked against
    // the group it was booked in, like on the server.
    final groupId = existing == null
        ? input.groupId
        : existing['groupId'] as String?;
    // Like the server: in a group, members book expenses and payments for
    // each other; outside one, you only book what you take part in.
    if (groupId != null) {
      final g = await Stores.groups.record(groupId).get(c);
      final members = g == null
          ? const <String>{}
          : LocalLedger.memberIds(g).toSet();
      if (!members.contains(me.id)) {
        throw const ApiError.validation('groupId', 'Group not found.');
      }
      if (!members.containsAll(involved)) {
        throw const ApiError.validation(
          'splits',
          'Everyone in the expense must be a member of the group.',
        );
      }
    } else {
      final known = (await _ledger.people(c)).keys.toSet()..add(me.id);
      if (!known.containsAll(involved)) {
        throw const ApiError.validation(
          'splits',
          'Add these people as friends first.',
        );
      }
      if (!involved.contains(me.id)) {
        throw const ApiError.validation(
          'splits',
          'You must be part of an expense outside a group.',
        );
      }
    }
    final at = _ledger.stamp();
    // Editing the expense that carries a series keeps the series' day unless
    // the date changes, so an edit of the copy booked on 28 February still
    // returns to the 31st, like the server.
    final kept = existing?['anchorDay'] as int?;
    final day = kept != null && existing?['date'] == formatDay(n.date)
        ? kept
        : n.date.day;
    final next = nextOccurrence(n.recurrence, n.date, day);
    final receiptId = _ledger.sealed ? input.receiptId : null;
    return {
      ...expenseJson(n, id: id, groupId: groupId, kind: kind),
      // The original split input, so the expense can be re-sent as-is
      // (import to a server, editing).
      'payers': [
        for (final p in input.payers) {'userId': p.userId, 'amount': p.amount},
      ],
      'splits': [
        if (n.method != 'itemized')
          for (final s in input.splits) {'userId': s.userId, 'value': s.value},
      ],
      'receiptId': receiptId,
      'receiptKid': receiptId != null && receiptId == existing?['receiptId']
          ? existing!['receiptKid']
          : null,
      'seriesSeed': next == null
          ? null
          : existing?['seriesSeed'] ?? _ledger.newId(),
      'customCategory': _ledger.sealed
          ? await _category(c, n.category, existing)
          : null,
      'nextDate': next == null ? null : formatDay(next),
      'anchorDay': next == null ? null : day,
      'createdBy': existing?['createdBy'] ?? me.id,
      'updatedBy': me.id,
      'createdAt': existing?['createdAt'] ?? at,
      'updatedAt': at,
      'deleted': false,
    };
  }

  /// A category of one's own travels with the expense, so others in an
  /// encrypted group can name it.
  Future<JsonMap?> _category(
    DatabaseClient c,
    String id,
    JsonMap? existing,
  ) async {
    if (existing?['category'] == id) {
      return existing!['customCategory'] as JsonMap?;
    }
    final own = await Stores.categories.record(id).get(c);
    if (own == null) return null;
    return {
      for (final key in const ['id', 'name', 'icon', 'group']) key: own[key],
    };
  }

  Future<void> _log(
    DatabaseClient c,
    String kind,
    JsonMap e, [
    Map<String, Object?> extra = const {},
  ]) async {
    final groupId = e['groupId'] as String?;
    final group = groupId == null ? null : await _ledger.group(groupId, c);
    await _ledger.record(
      c,
      kind,
      groupId: groupId,
      expenseId: e['id'] as String,
      data: {
        'description': e['description'],
        'amount': e['total'],
        'currency': e['currency'],
        'groupName': ?group?['name'],
        ...extra,
      },
      involved: [
        for (final s in (e['shares'] as List).cast<JsonMap>())
          s['userId'] as String,
      ],
    );
  }

  @override
  Future<Expense> create(ExpenseInput input) async {
    final db = await _ledger.db;
    final id = input.id ?? _ledger.newId();
    await db.transaction((txn) async {
      if (await Stores.expenses.record(id).exists(txn)) return;
      final e = await _build(txn, input, id: id);
      await Stores.expenses.record(id).put(txn, e);
      await _log(txn, 'expense.created', e);
    });
    return get(id);
  }

  /// The group of [e], when [e] is a group expense. People who left a group
  /// keep seeing the expenses they were part of, but only current members
  /// change them, since that moves the balances of everyone still in it.
  Future<JsonMap?> _editable(DatabaseClient c, JsonMap e, String meId) async {
    final groupId = e['groupId'] as String?;
    if (groupId == null) return null;
    final g = await _ledger.group(groupId, c);
    if (!LocalLedger.memberIds(g).contains(meId)) {
      throw ApiError.notFound('Expense');
    }
    return g;
  }

  @override
  Future<Expense> update(String id, ExpenseInput input) async {
    final db = await _ledger.db;
    await db.transaction((txn) async {
      final old = await _raw(txn, id);
      await _editable(txn, old, (await _ledger.me(txn)).id);
      if (LocalLedger.isDeleted(old)) {
        throw const ApiError.conflict('Restore the expense before editing it.');
      }
      // The server lets API clients edit payments, but the app never offers
      // it, so on the device a payment stays as it was recorded.
      if (old['kind'] == 'payment') {
        throw const ApiError.conflict('Payments cannot be edited.');
      }
      final e = await _build(txn, input, id: id, existing: old);
      await Stores.expenses.record(id).put(txn, e);
      await _log(txn, 'expense.updated', e);
    });
    return get(id);
  }

  Future<void> _setDeleted(String id, bool deleted) async {
    final db = await _ledger.db;
    await db.transaction((txn) async {
      final e = await _raw(txn, id);
      final me = await _ledger.me(txn);
      final g = await _editable(txn, e, me.id);
      if (LocalLedger.isDeleted(e) == deleted) return;
      // Leaving requires a settled balance, so deleting or restoring an
      // expense of someone who has left would give them a balance in a
      // group they can no longer act in.
      if (g != null) {
        final members = LocalLedger.memberIds(g).toSet();
        if (!(e['shares'] as List).cast<JsonMap>().every(
          (s) => members.contains(s['userId']),
        )) {
          throw ApiError.conflict(
            'Someone in this expense has left the group, so it cannot be '
            '${deleted ? 'deleted' : 'restored'}.',
          );
        }
      }
      final next = {
        ...e,
        'deleted': deleted,
        'updatedBy': me.id,
        'updatedAt': _ledger.stamp(),
      };
      await Stores.expenses.record(id).put(txn, next);
      await _log(txn, deleted ? 'expense.deleted' : 'expense.restored', next);
    });
  }

  @override
  Future<void> delete(String id) => _setDeleted(id, true);

  @override
  Future<Expense> restore(String id) async {
    await _setDeleted(id, false);
    return get(id);
  }

  @override
  Future<List<Comment>> comments(String id) async {
    final db = await _ledger.db;
    final people = await _ledger.directory(db);
    return [
      for (final c in await _comments(db, id))
        Comment.fromJson({
          ...c,
          'user': people[c['userId']] ?? {'id': c['userId'], 'name': 'Someone'},
        }),
    ];
  }

  @override
  Future<Comment> addComment(String id, String body) async {
    if (!_ledger.sealed) throw _needsServer;
    final text = body.trim();
    if (text.isEmpty || text.length > 2000) {
      throw const ApiError.validation(
        'body',
        'Write a comment of up to 2000 characters.',
      );
    }
    final db = await _ledger.db;
    final commentId = _ledger.newId();
    await db.transaction((txn) async {
      final me = await _ledger.me(txn);
      final e = await _raw(txn, id);
      await _editable(txn, e, me.id);
      await Stores.comments.record(commentId).put(txn, {
        'id': commentId,
        'expenseId': id,
        'groupId': e['groupId'],
        'userId': me.id,
        'body': text,
        'createdAt': _ledger.stamp(),
      });
      await _log(txn, 'comment.created', e);
    });
    return (await comments(id)).firstWhere((c) => c.id == commentId);
  }

  @override
  Future<void> deleteComment(String commentId) async {
    if (!_ledger.sealed) throw _needsServer;
    final db = await _ledger.db;
    await db.transaction((txn) async {
      final comment = Stores.comments.record(commentId);
      final known = await comment.get(txn);
      if (known?['userId'] != (await _ledger.me(txn)).id) {
        throw ApiError.notFound('Comment');
      }
      await comment.delete(txn);
    });
  }

  @override
  Future<Expense> recordPayment({
    String? id,
    String? groupId,
    required String fromUserId,
    required String toUserId,
    required int amount,
    required String currency,
    String? date,
    String? notes,
  }) async {
    if (fromUserId == toUserId) {
      throw const ApiError.validation(
        'toUserId',
        'Choose two different people.',
      );
    }
    final db = await _ledger.db;
    final paymentId = id ?? _ledger.newId();
    await db.transaction((txn) async {
      if (await Stores.expenses.record(paymentId).exists(txn)) return;
      final me = await _ledger.me(txn);
      if (groupId == null && me.id != fromUserId && me.id != toUserId) {
        throw const ApiError.validation(
          'fromUserId',
          'You must be part of a payment outside a group.',
        );
      }
      final input = ExpenseInput.payment(
        groupId: groupId,
        from: fromUserId,
        to: toUserId,
        amount: amount,
        currency: currency,
        date: date ?? formatDay(_ledger.today()),
        notes: notes,
      );
      final e = await _build(txn, input, id: paymentId, kind: 'payment');
      await Stores.expenses.record(paymentId).put(txn, e);
      final people = await _ledger.directory(txn);
      await _log(txn, 'payment.created', e, {
        'fromName': people[fromUserId]?['name'],
        'toName': people[toUserId]?['name'],
      });
    });
    return get(paymentId);
  }
}
