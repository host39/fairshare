import 'package:sembast/sembast.dart';

import 'package:splitspends/core/models/json.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends_ledger/ledger.dart';

/// What an encrypted record holds. The names are part of the format.
enum RecordKind {
  group,
  person,
  category,
  expense,
  comment,
  activity;

  StoreRef<String, JsonMap> get store => switch (this) {
    group => Stores.groups,
    person => Stores.people,
    category => Stores.categories,
    expense => Stores.expenses,
    comment => Stores.comments,
    activity => Stores.activity,
  };

  /// The id of a record on the server, which is always a UUID.
  String id(String key) =>
      this == category ? key.substring('custom.'.length) : key;

  static RecordKind? parse(Object? name) =>
      values.where((kind) => kind.name == name).firstOrNull;
}

/// The space [record] belongs to, null when it is not this account's to
/// send: people and categories that came with someone else's group.
String? spaceOf(RecordKind kind, JsonMap record, String account) =>
    switch (kind) {
      RecordKind.group => record['id'] as String,
      _ when record['shared'] == true => null,
      _ => record['groupId'] as String? ?? account,
    };

/// Deep equality of decoded JSON.
bool same(Object? a, Object? b) {
  if (a is Map && b is Map) {
    return a.length == b.length &&
        a.entries.every((e) => b.containsKey(e.key) && same(e.value, b[e.key]));
  }
  if (a is List && b is List) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (!same(a[i], b[i])) return false;
    }
    return true;
  }
  return a == b;
}

/// Whether [value], written by another member's app, is a sound [kind] of
/// record for [space]. Anything else is left out, so it cannot break a
/// screen or a balance.
bool sound(
  RecordKind kind,
  JsonMap value, {
  required String id,
  required String space,
  required String account,
}) {
  bool text(List<String> keys) => keys.every((key) => value[key] is String);
  final key = value['id'];
  if (key is! String || !_keyed(kind, key, id)) return false;
  if (spaceOf(kind, value, account) != space) return false;
  return switch (kind) {
    RecordKind.group =>
      text(['name', 'defaultCurrency', 'createdAt', 'updatedAt']) &&
          _texts(value['memberIds']) &&
          _maps(value['people']) &&
          (value['people'] as List).every(
            (p) => (p as Map)['id'] is String && p['name'] is String,
          ),
    RecordKind.person => text(['name']) && key != account,
    RecordKind.category => text(['name', 'updatedAt']),
    RecordKind.expense =>
      text(['description', 'currency', 'kind', 'createdAt', 'updatedAt']) &&
          value['total'] is int &&
          value['date'] is String &&
          parseDay(value['date'] as String) != null &&
          _balanced(value),
    RecordKind.comment => text(['expenseId', 'userId', 'body', 'createdAt']),
    RecordKind.activity =>
      text(['kind', 'actorId', 'createdAt']) && value['data'] is Map,
  };
}

bool _keyed(RecordKind kind, String key, String id) =>
    kind == RecordKind.category ? key == 'custom.$id' : key == id;

bool _texts(Object? list) => list is List && list.every((e) => e is String);

bool _maps(Object? list) => list is List && list.every((e) => e is Map);

bool _balanced(JsonMap expense) {
  final shares = expense['shares'];
  if (!_maps(shares)) return false;
  var paid = 0, owed = 0;
  for (final share in (shares as List).cast<Map<String, Object?>>()) {
    if (share['userId'] is! String) return false;
    final (p, o) = (share['paid'], share['owed']);
    if (p is! int || o is! int) return false;
    paid += p;
    owed += o;
  }
  return paid == expense['total'] && owed == expense['total'];
}

/// What stays when [mine] and [theirs] both changed [base]. Null is a
/// deleted record, or one that was not there.
JsonMap? merge(RecordKind kind, JsonMap? base, JsonMap? mine, JsonMap? theirs) {
  if (mine == null || theirs == null) return theirs;
  // Two devices made it at once, such as the copy of a repeating expense.
  if (base == null) return theirs;
  return switch (kind) {
    RecordKind.group => _group(base, mine, theirs),
    RecordKind.comment || RecordKind.activity => theirs,
    _ => _later(mine, theirs) ? mine : theirs,
  };
}

bool _later(JsonMap a, JsonMap b) {
  DateTime at(JsonMap r) =>
      DateTime.tryParse('${r['updatedAt'] ?? r['createdAt']}') ??
      DateTime.utc(1970);
  return at(a).isAfter(at(b));
}

JsonMap _group(JsonMap base, JsonMap mine, JsonMap theirs) {
  final merged = {...theirs};
  for (final MapEntry(:key, :value) in mine.entries) {
    if (!same(value, base[key])) merged[key] = value;
  }
  List<String> members(JsonMap g) =>
      (g['memberIds'] as List? ?? const []).cast<String>();
  final before = members(base).toSet(), here = members(mine);
  merged['memberIds'] = [
    for (final id in members(theirs))
      if (!before.contains(id) || here.contains(id)) id,
    for (final id in here)
      if (!before.contains(id) && !members(theirs).contains(id)) id,
  ];
  Map<Object?, Object?> people(JsonMap g) => {
    for (final p in (g['people'] as List? ?? const [])) (p as Map)['id']: p,
  };
  final known = people(base);
  merged['people'] = {
    ...people(theirs),
    for (final MapEntry(:key, :value) in people(mine).entries)
      if (!same(value, known[key])) key: value,
  }.values.toList();
  merged['updatedAt'] = (_later(mine, theirs) ? mine : theirs)['updatedAt'];
  return merged;
}
