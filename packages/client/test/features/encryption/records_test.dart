import 'package:flutter_test/flutter_test.dart';

import 'package:splitspends/core/models/json.dart';
import 'package:splitspends/features/encryption/domain/records.dart';

JsonMap _expense(String id, String? group, List<String> people) => {
  'id': id,
  'groupId': group,
  'recurrence': 'none',
  'shares': [
    for (final person in people) {'userId': person, 'paid': 0, 'owed': 0},
  ],
};

void main() {
  test('groups get the ids of their keys and everyone else a name', () {
    final records = toRecords(
      Readable(
        me: 'me',
        account: 'account',
        groups: [
          {
            'id': 'old',
            'name': 'Trip',
            'archived': true,
            'members': [
              {'id': 'me', 'name': 'Ada'},
              {'id': 'sam', 'name': 'Sam'},
            ],
          },
        ],
        expenses: [
          _expense('a', 'old', ['me', 'sam', 'gone']),
          _expense('b', 'left', ['me', 'zoe']),
        ],
        comments: [
          {
            'id': 'c',
            'expenseId': 'a',
            'body': 'Hi',
            'user': {'id': 'me', 'name': 'Ada'},
          },
        ],
        categories: const [],
        friends: const [],
        activity: const [],
      ),
      groupIds: {'old': 'new'},
      now: '2026-01-01T00:00:00.000Z',
      newId: () => 'seed',
    );
    expect(records.groups.single['id'], 'new');
    expect(records.groups.single['archived'], isTrue);
    expect(records.groups.single['memberIds'], ['account', 'sam']);
    // The expense of the group they left stays behind.
    final expense = records.expenses.single;
    expect((expense['id'], expense['groupId']), ('a', 'new'));
    expect(
      [for (final s in expense['shares'] as List) (s as Map)['userId']],
      ['account', 'sam', 'gone'],
    );
    expect(records.comments.single['userId'], 'account');
    expect(
      {for (final p in records.people) p['id']: p['name']},
      {'sam': 'Sam', 'gone': 'Former member'},
    );
  });
}
