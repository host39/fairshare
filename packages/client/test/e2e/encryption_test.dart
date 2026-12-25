// Encrypted accounts against a running server, see scripts/ci/app-e2e.sh.
// Each device is the app's own providers, so only the screens are missing.
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';

import 'package:fairshare/core/api/api_error.dart';
import 'package:fairshare/core/auth/session.dart';
import 'package:fairshare/core/sealed/providers.dart';
import 'package:fairshare/features/categories/data/providers.dart';
import 'package:fairshare/features/categories/domain/categories_repository.dart';
import 'package:fairshare/features/expenses/domain/expense.dart';
import 'package:fairshare/features/expenses/domain/expenses_repository.dart';
import 'package:fairshare/features/groups/domain/group.dart';
import 'package:fairshare/features/invites/domain/invite.dart';
import 'package:fairshare/features/receipts/data/providers.dart';

import 'device.dart';
import 'mailbox.dart';

const _passphrase = 'correct horse battery';

/// The smallest picture there is.
final _picture = base64Decode(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
);

Matcher _refused(String code) =>
    throwsA(isA<ApiError>().having((e) => e.code, 'code', code));

void main() {
  final url = Platform.environment['FAIRSHARE_E2E_URL'];
  final smtp = Platform.environment['FAIRSHARE_E2E_SMTP'];
  final skip = url == null || smtp == null
      ? 'Run it with scripts/ci/app-e2e.sh'
      : false;

  test(
    'an account is encrypted, shared and made readable again',
    skip: skip,
    () async {
      final mailbox = await Mailbox.open(int.parse(smtp!));
      addTearDown(mailbox.close);
      final stamp = DateTime.now().microsecondsSinceEpoch;
      Future<Device> device(String name) async {
        final device = await Device.signIn(
          url!,
          mailbox,
          '${name.toLowerCase()}-$stamp@example.com',
          name,
        );
        addTearDown(device.dispose);
        return device;
      }

      Future<Map<String, int>> balances(Device device, String group) async => {
        for (final m in (await device.groups.balances(group)).members)
          for (final b in m.balances) m.userId: b.amount,
      };

      // A readable account with a bit of everything.
      final ada = await device('Ada');
      var group = await ada.groups.create(
        const GroupInput(
          name: 'Trip',
          defaultCurrency: 'EUR',
          members: [
            MemberInput(name: 'Sam'),
            MemberInput(name: 'Kim'),
          ],
        ),
      );
      final category = await ada.container
          .read(categoriesRepositoryProvider)
          .create(const CategoryInput(name: 'Boats', icon: 'star'));
      final receipt = await ada.container
          .read(receiptsRepositoryProvider)
          .upload(Uint8List.fromList(_picture), 'boat.png', 'image/png');
      final sam = group.members.firstWhere((m) => m.name == 'Sam').id;
      ExpenseInput dinner(String group, String me, List<String> people) =>
          ExpenseInput(
            groupId: group,
            description: 'Boat',
            currency: 'EUR',
            total: 9000,
            date: '2026-11-02',
            category: category.id,
            receiptId: receipt.id,
            payers: [Payer(userId: me, amount: 9000)],
            splits: [for (final id in people) SplitEntry(userId: id)],
          );
      final boat = await ada.expenses.create(
        dinner(group.id, ada.me.id, [for (final m in group.members) m.id]),
      );
      await ada.expenses.addComment(boat.id, 'Worth it');

      // On.
      final recovery = await ada.encrypt(_passphrase);
      expect(ada.mode, AppMode.encrypted);
      expect(ada.state.waiting, 0);
      group = (await ada.groups.list()).single;
      expect(await balances(ada, group.id), {
        ada.me.id: 6000,
        for (final m in group.members)
          if (m.id != ada.me.id) m.id: -3000,
      });
      await expectLater(
        ada.api.getList('/groups', (g) => g),
        _refused('ENCRYPTION_ON'),
      );
      final sealed = (await ada.expenses.list(const ExpenseQuery()))
          .items
          .single;
      expect(sealed.commentCount, 1);
      expect(sealed.category, category.id);

      // Another device reads the same with the recovery key.
      final tablet = await device('Ada');
      await tablet.container.read(sealedKeysProvider.future);
      expect(tablet.container.read(lockedProvider), isTrue);
      await expectLater(
        tablet.container
            .read(sealedAccountProvider)
            .unlock(passphrase: 'not the passphrase'),
        _refused('VAULT_WrongSecret'),
      );
      await tablet.container
          .read(sealedAccountProvider)
          .unlock(recovery: recovery);
      await tablet.sync();
      expect(await balances(tablet, group.id), await balances(ada, group.id));
      expect(
        await tablet.container
            .read(receiptsRepositoryProvider)
            .image(sealed.receiptId!),
        _picture,
      );
      expect(
        (await tablet.expenses.comments(sealed.id)).single.body,
        'Worth it',
      );

      // Both devices change the group before either syncs.
      await ada.groups.update(group.id, const GroupInput(name: 'Sailing'));
      await tablet.groups.addMember(group.id, name: 'Lee');
      await ada.sync();
      await tablet.sync();
      await ada.sync();
      for (final device in [ada, tablet]) {
        final merged = await device.groups.get(group.id);
        expect(merged.name, 'Sailing');
        expect(merged.members.map((m) => m.name), containsAll(['Sam', 'Lee']));
      }

      // Ben takes Sam's place in the group.
      final ben = await device('Ben');
      await ben.encrypt('another horse battery');
      final invite = await (await ada.sharing).invite(group.id);
      final link = JoinLink.parse(invite.url)!;
      expect(
        await (await ben.sharing).join(link.token, link.manager!, link.code!),
        'Ada',
      );
      await ben.sync();
      expect(ben.state.joining, hasLength(1));
      expect(await ben.groups.list(), isEmpty);
      final request = (await (await ada.sharing).requests(group.id))
          .asking
          .single;
      expect(request.id, ben.me.id);
      final key = await (await ada.sharing).key(request.id);
      expect(sameDigits(key.code, await (await ben.sharing).code()), isTrue);
      await (await ada.sharing).approve(group.id, request, key, replaces: sam);
      await ben.sync();
      expect(ben.state.joining, isEmpty);
      expect((await balances(ben, group.id))[ben.me.id], -3000);
      expect(await balances(ben, group.id), await balances(ada, group.id));
      expect(
        (await ben.groups.get(group.id)).members.map((m) => m.name),
        contains('Ada'),
      );

      // A group made here, with the id the form gives every new group.
      final made = await ada.groups.create(
        const GroupInput(
          id: '00000000-0000-4000-8000-000000000001',
          name: 'Hut',
          members: [MemberInput(name: 'Zoe')],
        ),
      );
      await (await ada.sharing).invite(made.id);
      await ada.sync();
      await tablet.sync();
      expect((await tablet.groups.get(made.id)).name, 'Hut');
      await ada.groups.delete(made.id);

      // A new receipt and a comment reach the other side.
      final note = await ben.container
          .read(receiptsRepositoryProvider)
          .upload(Uint8List.fromList(_picture), 'n.png', 'image/png');
      final snack = await ben.expenses.create(
        ExpenseInput(
          groupId: group.id,
          description: 'Snack',
          currency: 'EUR',
          total: 6000,
          date: '2026-11-03',
          receiptId: note.id,
          payers: [Payer(userId: ben.me.id, amount: 6000)],
          splits: [
            SplitEntry(userId: ben.me.id),
            SplitEntry(userId: ada.me.id),
          ],
        ),
      );
      await ben.expenses.addComment(snack.id, 'Even now');
      await ben.sync();
      await ada.sync();
      expect((await ada.expenses.comments(snack.id)).single.user.name, 'Ben');
      expect(
        await ada.container.read(receiptsRepositoryProvider).image(note.id),
        _picture,
      );
      expect((await balances(ada, group.id))[ben.me.id], isNull);

      // Turning it off waits for Ben to leave.
      await expectLater(ada.encryption.turnOff(), _refused('CONFLICT'));
      await ben.groups.removeMember(group.id, ben.me.id);
      expect(await ben.groups.list(), isEmpty);
      await ada.sync();
      await tablet.sync();
      expect(
        (await ada.groups.get(group.id)).members.map((m) => m.id),
        isNot(contains(ben.me.id)),
      );
      await expectLater(
        ben.api.getData('/sealed/${group.id}/records', (d) => d),
        _refused('ENTITY_NOT_FOUND'),
      );
      final before = await balances(ada, group.id);
      await ada.groups.update(group.id, const GroupInput(name: 'After Ben'));
      await ada.sync();
      await tablet.sync();
      expect((await tablet.groups.get(group.id)).name, 'After Ben');

      // Off.
      await ada.encryption.turnOff();
      expect(ada.mode, AppMode.connected);
      final readable = (await ada.groups.list()).single;
      expect(readable.name, 'After Ben');
      final after = await balances(ada, readable.id);
      expect(after[ada.me.id], before[tablet.me.id]);
      final back = (await ada.expenses.list(const ExpenseQuery())).items;
      expect(back, hasLength(2));
      for (final e in back) {
        expect(
          await ada.container
              .read(receiptsRepositoryProvider)
              .image(e.receiptId!),
          isNotEmpty,
        );
        expect(await ada.expenses.comments(e.id), hasLength(1));
      }

      // The other device asks whether this was the person's doing.
      tablet.container.invalidate(sealedSyncProvider);
      await expectLater(tablet.sync(), _refused('VAULT_Ended'));
      expect(tablet.mode, AppMode.encrypted);
      await tablet.container.read(sealedAccountProvider).leave();
      expect(tablet.mode, AppMode.connected);
    },
    timeout: const Timeout(Duration(minutes: 3)),
  );

  test('someone who refuses a group can ask again', skip: skip, () async {
    final mailbox = await Mailbox.open(int.parse(smtp!));
    addTearDown(mailbox.close);
    final stamp = DateTime.now().microsecondsSinceEpoch;
    Future<Device> device(String name) async {
      final device = await Device.signIn(
        url!,
        mailbox,
        '${name.toLowerCase()}-$stamp@guest.example.com',
        name,
      );
      addTearDown(device.dispose);
      await device.encrypt(_passphrase);
      return device;
    }

    final ada = await device('Ada');
    final ben = await device('Ben');
    final group = await ada.groups.create(const GroupInput(name: 'Hut'));
    final invite = await (await ada.sharing).invite(group.id);
    final link = JoinLink.parse(invite.url)!;
    Future<void> letIn() async {
      await (await ben.sharing).join(link.token, link.manager!, link.code!);
      final waiting = await (await ada.sharing).requests(group.id);
      expect(waiting.left, isEmpty);
      final person = waiting.asking.single;
      final key = await (await ada.sharing).key(person.id);
      await (await ada.sharing).approve(group.id, person, key);
      expect((await (await ada.sharing).requests(group.id)).asking, isEmpty);
    }

    await letIn();
    // Ben's device did not take the key yet, so nobody else could manage
    // the group.
    await expectLater(
      ada.groups.removeMember(group.id, ada.me.id),
      _refused('CONFLICT'),
    );
    final members = (await ada.groups.get(group.id)).members;
    expect(members.map((m) => m.id), {ada.me.id, ben.me.id});

    await (await ben.sharing).withdraw(group.id);
    final gone = await (await ada.sharing).requests(group.id);
    expect(gone.left, {ben.me.id});
    expect(gone.asking, isEmpty);
    await ada.groups.removeMember(group.id, ben.me.id);
    expect((await (await ada.sharing).requests(group.id)).left, isEmpty);

    await letIn();
    await (await ben.sharing).withdraw(group.id);
    await letIn();
    await ben.sync();
    expect((await ben.groups.get(group.id)).name, 'Hut');
    await ada.groups.removeMember(group.id, ada.me.id);
    await ben.sync();
    await ben.groups.update(group.id, const GroupInput(name: 'Ours'));
    await ben.sync();
    expect((await ben.groups.get(group.id)).members.single.id, ben.me.id);
  }, timeout: const Timeout(Duration(minutes: 3)));
}

bool sameDigits(String a, String b) =>
    a.replaceAll(' ', '') == b.replaceAll(' ', '');
