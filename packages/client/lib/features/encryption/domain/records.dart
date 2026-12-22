import 'package:splitspends/core/models/json.dart';

/// Everything an account can read on the server, as the API answers it.
class Readable {
  Readable({
    required this.me,
    required this.account,
    required this.groups,
    required this.expenses,
    required this.comments,
    required this.categories,
    required this.friends,
    required this.activity,
  });

  /// The person's id on the server.
  final String me;

  /// Their account's id, which encrypted records use for them.
  final String account;
  final List<JsonMap> groups;
  final List<JsonMap> expenses;
  final List<JsonMap> comments;
  final List<JsonMap> categories;
  final List<JsonMap> friends;
  final List<JsonMap> activity;
}

/// The same data as records of the on-device ledger.
typedef Records = ({
  List<JsonMap> people,
  List<JsonMap> groups,
  List<JsonMap> expenses,
  List<JsonMap> comments,
  List<JsonMap> categories,
  List<JsonMap> activity,
});

/// Turns [from] into records. [groupIds] gives each group the id of its key,
/// [now] is a timestamp and [newId] makes ids.
///
/// Everyone else becomes a person known by name: people with an account
/// could no longer be reached under it. Expenses of groups the person left
/// stay with those groups.
Records toRecords(
  Readable from, {
  required Map<String, String> groupIds,
  required String now,
  required String Function() newId,
}) {
  final ids = {...groupIds, from.me: from.account};
  final known = {null, for (final g in from.groups) g['id']};
  final people = <String, JsonMap>{};
  void meet(Object? raw) {
    final user = (raw! as Map).cast<String, Object?>();
    final id = user['id']! as String;
    if (id == from.me) return;
    people.putIfAbsent(
      id,
      () => {
        'id': id,
        'name': _name(user),
        'email': user['email'],
        'avatarColor': user['avatarColor'],
        'createdAt': now,
      },
    );
  }

  final expenses = [
    for (final e in from.expenses)
      if (known.contains(e['groupId'])) e,
  ];
  final kept = {for (final e in expenses) e['id']};
  final comments = [
    for (final c in from.comments)
      if (kept.contains(c['expenseId'])) c,
  ];
  final activity = [
    for (final a in from.activity)
      if (known.contains(a['groupId'])) a,
  ];
  for (final friend in from.friends) {
    meet(friend['user']);
  }
  for (final group in from.groups) {
    (group['members'] as List).forEach(meet);
  }
  for (final comment in comments) {
    meet(comment['user']);
  }
  for (final event in activity) {
    meet(event['actor']);
  }
  Iterable<String> named(JsonMap e) => [
    for (final s in (e['shares'] as List).cast<JsonMap>())
      s['userId'] as String,
  ];
  for (final id in expenses.expand(named)) {
    meet({'id': id, 'name': 'Former member'});
  }

  final own = {for (final c in from.categories) c['id']: c};
  final groupOf = {for (final e in expenses) e['id']: e['groupId']};
  final records = (
    people: people.values.toList(),
    groups: [
      for (final g in from.groups)
        {
          for (final key in const [
            'id',
            'name',
            'kind',
            'defaultCurrency',
            'simplifyDebts',
            'emoji',
            'color',
            'archived',
            'defaultSplit',
            'createdAt',
            'updatedAt',
          ])
            key: g[key],
          'memberIds': [for (final m in g['members'] as List) (m as Map)['id']],
          // Members are added when the group is sent.
          'people': [
            for (final id in {
              for (final e in expenses)
                if (e['groupId'] == g['id']) ...named(e),
            })
              if (people[id] case final person?)
                {
                  'id': id,
                  'name': person['name'],
                  'avatarColor': person['avatarColor'],
                  'account': false,
                },
          ],
        },
    ],
    expenses: [
      for (final e in expenses)
        {
          for (final MapEntry(:key, :value) in e.entries)
            if (key != 'myBalance' && key != 'commentCount') key: value,
          'seriesSeed': e['recurrence'] == 'none' ? null : newId(),
          'customCategory': _category(own[e['category']]),
        },
    ],
    comments: [
      for (final c in comments)
        {
          'id': c['id'],
          'expenseId': c['expenseId'],
          'groupId': groupOf[c['expenseId']],
          'userId': (c['user'] as Map)['id'],
          'body': c['body'],
          'createdAt': c['createdAt'],
        },
    ],
    categories: [
      for (final c in from.categories)
        if (c['custom'] == true)
          {
            ..._category(c)!,
            'deleted': false,
            if (c['mine'] != true) 'shared': true,
            'createdAt': now,
            'updatedAt': now,
          },
    ],
    activity: [
      for (final (i, a) in activity.indexed)
        {
          'id': a['id'],
          'kind': a['kind'],
          'actorId': (a['actor'] as Map)['id'],
          'groupId': a['groupId'],
          'expenseId': a['expenseId'],
          'data': a['data'] ?? const <String, Object?>{},
          'involved': const <String>[],
          'createdAt': a['createdAt'],
          'seq': activity.length - i,
        },
    ],
  );
  List<JsonMap> renamed(List<JsonMap> list) => [
    for (final record in list) renameIds(record, ids),
  ];
  return (
    people: records.people,
    groups: renamed(records.groups),
    expenses: renamed(records.expenses),
    comments: renamed(records.comments),
    categories: records.categories,
    activity: renamed(records.activity),
  );
}

String _name(Map<String, Object?> user) {
  final name = (user['name'] as String?)?.trim() ?? '';
  if (name.isNotEmpty) return name;
  final mail = user['email'] as String? ?? '';
  return mail.isEmpty ? 'Someone' : mail.split('@').first;
}

JsonMap? _category(JsonMap? c) => c == null || c['custom'] != true
    ? null
    : {
        for (final key in const ['id', 'name', 'icon', 'group']) key: c[key],
      };

/// [record] with every id that is a key of [ids] replaced, wherever it
/// stands: as a value, in a list, or as a key.
JsonMap renameIds(JsonMap record, Map<String, String> ids) {
  Object? walk(Object? value) => switch (value) {
    String() => ids[value] ?? value,
    List<Object?>() => value.map(walk).toList(),
    Map<Object?, Object?>() => <String, Object?>{
      for (final MapEntry(:key, :value) in value.entries)
        ids[key] ?? key! as String: walk(value),
    },
    _ => value,
  };
  return walk(record)! as JsonMap;
}
