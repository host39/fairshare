import 'package:flutter_test/flutter_test.dart';

import 'package:splitspends/core/models/json.dart';
import 'package:splitspends/core/sealed/records.dart';

const _early = '2026-01-01T00:00:00.000Z';
const _late = '2026-01-02T00:00:00.000Z';

JsonMap _group({
  String name = 'Trip',
  List<String> members = const ['ada', 'sam'],
  String at = _early,
}) => {
  'id': 'g',
  'name': name,
  'defaultCurrency': 'EUR',
  'memberIds': members,
  'people': [
    for (final id in members) {'id': id, 'name': id},
  ],
  'createdAt': _early,
  'updatedAt': at,
};

JsonMap _expense({int owed = 500, String? group = 'g', String at = _early}) => {
  'id': 'e',
  'groupId': group,
  'kind': 'expense',
  'description': 'Dinner',
  'currency': 'EUR',
  'total': 1000,
  'date': '2026-01-01',
  'shares': [
    {'userId': 'ada', 'paid': 1000, 'owed': 500},
    {'userId': 'sam', 'paid': 0, 'owed': owed},
  ],
  'createdAt': _early,
  'updatedAt': at,
};

void main() {
  test('two changes to a group are both kept', () {
    final merged = merge(
      RecordKind.group,
      _group(),
      _group(name: 'Sailing', members: ['ada'], at: _early),
      _group(members: ['ada', 'sam', 'ben'], at: _late),
    )!;
    expect(merged['name'], 'Sailing');
    expect(merged['memberIds'], ['ada', 'ben']);
    expect(merged['updatedAt'], _late);
    expect([
      for (final p in merged['people'] as List) (p as Map)['id'],
    ], containsAll(['ada', 'sam', 'ben']));
  });

  test('the later change of an expense wins and a deletion always does', () {
    final mine = _expense(at: _late), theirs = _expense();
    final base = _expense();
    expect(merge(RecordKind.expense, base, mine, theirs), mine);
    expect(merge(RecordKind.expense, base, theirs, mine), mine);
    expect(merge(RecordKind.expense, base, mine, null), isNull);
    expect(merge(RecordKind.expense, base, null, theirs), theirs);
  });

  test(
    'records that would break a balance or belong elsewhere are refused',
    () {
      bool ok(JsonMap value, {String id = 'e', String space = 'g'}) => sound(
        RecordKind.expense,
        value,
        id: id,
        space: space,
        account: 'ada',
      );
      expect(ok(_expense()), isTrue);
      expect(ok(_expense(owed: 499)), isFalse);
      expect(ok(_expense(), id: 'other'), isFalse);
      expect(ok(_expense(), space: 'other'), isFalse);
      expect(ok(_expense(group: null)), isFalse);
      expect(ok(_expense(group: null), space: 'ada'), isTrue);
      expect(ok({..._expense(), 'date': 'soon'}), isFalse);
      expect(ok({..._expense(), 'shares': null}), isFalse);
    },
  );
}
