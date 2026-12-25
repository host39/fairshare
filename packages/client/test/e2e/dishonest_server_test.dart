// What an encrypted account takes from a server that lies, see
// scripts/ci/app-e2e.sh.
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:sembast/sembast.dart';

import 'package:fairshare/core/api/api_error.dart';
import 'package:fairshare/core/auth/session.dart';
import 'package:fairshare/core/models/json.dart';
import 'package:fairshare/core/sealed/keyring.dart';
import 'package:fairshare/core/sealed/providers.dart';
import 'package:fairshare/core/sealed/vault_error.dart';
import 'package:fairshare/core/storage/local_db.dart';
import 'package:fairshare/features/groups/domain/group.dart';
import 'package:fairshare/features/invites/domain/invite.dart';

import 'device.dart';
import 'mailbox.dart';
import 'meddler.dart';

void main() {
  final url = Platform.environment['FAIRSHARE_E2E_URL'];
  final smtp = Platform.environment['FAIRSHARE_E2E_SMTP'];

  test(
    'old copies, old keys and a restored server change nothing',
    skip: url == null || smtp == null
        ? 'Run it with scripts/ci/app-e2e.sh'
        : false,
    () async {
      final mailbox = await Mailbox.open(int.parse(smtp!));
      addTearDown(mailbox.close);
      final stamp = DateTime.now().microsecondsSinceEpoch;
      final server = Meddler();
      Future<Device> device(String name, {Meddler? through}) async {
        final device = await Device.signIn(
          url!,
          mailbox,
          '${name.toLowerCase()}-$stamp@liar.example.com',
          name,
          through: through,
        );
        addTearDown(device.dispose);
        return device;
      }

      final ada = await device('Ada', through: server);
      final recovery = await ada.encrypt('correct horse battery');
      final group = await ada.groups.create(const GroupInput(name: 'First'));
      await ada.sync();
      final records = '/sealed/${group.id}/records';

      Future<String> name(Device device) async =>
          (await device.groups.get(group.id)).name;
      Future<JsonMap> space(Device device) async {
        final db = await device.container.read(sealedDatabaseProvider.future);
        return (await Stores.spaces.record(group.id).get(db))!;
      }

      Future<JsonMap> sealed() async {
        final page = await ada.api.getData(records, (d) => d as JsonMap);
        return (page['records'] as List).cast<JsonMap>().firstWhere(
          (r) => r['id'] == group.id,
        );
      }

      /// Syncs with a server whose only record of the group is [record].
      Future<void> answer(JsonMap record, {required int revision}) async {
        server.change = (request, body) {
          if (request == 'GET /api/v1/sealed') {
            for (final s in (body['items'] as List).cast<JsonMap>()) {
              if (s['id'] == group.id) s['revision'] = revision;
            }
          } else if (request == 'GET /api/v1$records') {
            body['data'] = {
              ...body['data'] as JsonMap,
              'records': [
                {...record, 'revision': revision},
              ],
              'more': false,
            };
          }
          return body;
        };
        await ada.sync();
        server.change = null;
      }

      // An old copy as if it were new.
      final first = await sealed();
      await ada.groups.update(group.id, const GroupInput(name: 'Second'));
      await ada.sync();
      final cursor = (await space(ada))['cursor'] as int;
      await answer({...first, 'version': 90}, revision: cursor + 50);
      expect(await name(ada), 'Second');

      // Honest again, and behind what the device read.
      await ada.sync();
      expect(await name(ada), 'Second');
      await ada.groups.update(group.id, const GroupInput(name: 'Third'));
      await ada.sync();
      final tablet = await device('Ada');
      await tablet.container.read(sealedKeysProvider.future);
      await tablet.container
          .read(sealedAccountProvider)
          .unlock(recovery: recovery);
      await tablet.sync();
      expect(await name(tablet), 'Third');

      // Restored from a backup made before the last changes.
      await answer({...first, 'version': 1}, revision: 1);
      expect(await name(ada), 'Third');
      expect(ada.state.waiting, 0);
      await tablet.sync();
      expect(await name(tablet), 'Third');

      // Ben had the group's key and was removed.
      final ben = await device('Ben');
      await ben.encrypt('another horse battery');
      final invite = await (await ada.sharing).invite(group.id);
      final link = JoinLink.parse(invite.url)!;
      await (await ben.sharing).join(link.token, link.manager!, link.code!);
      final request = (await (await ada.sharing).requests(group.id))
          .asking
          .single;
      await (await ada.sharing).approve(
        group.id,
        request,
        await (await ada.sharing).key(request.id),
      );
      await ben.sync();
      final old = (await space(ben))['group'];
      await ada.sync();
      await ada.groups.removeMember(group.id, ben.me.id);
      await ada.sync();
      await ada.sync();
      final current = (await space(ada))['group']! as Map;
      expect(
        (current['header'] as Map)['kid'],
        isNot(((old! as Map)['header'] as Map)['kid']),
      );

      Future<void> forge(Object? key, {required int version}) async {
        final db = await ada.container.read(sealedDatabaseProvider.future);
        final value = await Stores.groups.record(group.id).get(db);
        final made =
            (await ask('seal', {
                  'holder': {'group': key},
                  'records': [
                    {
                      'id': group.id,
                      'value': {
                        'type': 'group',
                        'edit': 1000,
                        'value': {...value!, 'name': 'Forged'},
                      },
                    },
                  ],
                }) as List).single
                as Map;
        final revision = (await space(ada))['cursor'] as int;
        await answer({
          ...await sealed(),
          'version': version,
          'kid': made['kid'],
          'sealed': made['sealed'],
        }, revision: revision + 1);
      }

      await forge(old, version: 1000);
      expect(await name(ada), 'Third');
      // The same from someone who has the key.
      await forge(current, version: 1001);
      expect(await name(ada), 'Forged');
    },
    timeout: const Timeout(Duration(minutes: 3)),
  );

  test(
    'an end of encryption that the server refused is not followed later',
    skip: url == null || smtp == null
        ? 'Run it with scripts/ci/app-e2e.sh'
        : false,
    () async {
      const passphrase = 'correct horse battery';
      const vault = '/api/auth/vault';
      final mailbox = await Mailbox.open(int.parse(smtp!));
      addTearDown(mailbox.close);
      final server = Meddler();
      final stamp = DateTime.now().microsecondsSinceEpoch;
      final ada = await Device.signIn(
        url!,
        mailbox,
        'ada-$stamp@refuser.example.com',
        'Ada',
        through: server,
      );
      addTearDown(ada.dispose);
      await ada.encrypt(passphrase);
      await ada.groups.create(const GroupInput(name: 'First'));
      await ada.sync();
      final kept = await ada.container.read(keyRingProvider).read(ada.me.id);

      Iterable<String> ends() => [
        for (final (request, body) in server.sent)
          if (request == 'POST $vault/disable') body,
      ];

      /// Turns encryption off while the server refuses [request], and on
      /// again with the vault that is left.
      Future<void> refuse(String request) async {
        const broken = {'error': 'Broken', 'code': 'INTERNAL_ERROR'};
        server.instead[request] = (500, broken);
        await ada.encryption.turnOff();
        server.instead.clear();
        expect(ada.mode, AppMode.connected);
        expect((await ada.groups.list()).single.name, 'First');
        expect((await ada.encryption.status()).vault, isTrue);
        await ada.encryption.turnOn(passphrase: passphrase);
        await ada.sync();
        expect(ada.mode, AppMode.encrypted);
      }

      // Refused when asked, so the server gets no signed end.
      await refuse('GET $vault/disable');
      expect(ends(), isEmpty);
      // Refused once it had the signed end.
      await refuse('POST $vault/disable');
      final end = jsonDecode(ends().single) as JsonMap;

      // Later the server hides the vault and shows that end.
      server.instead['GET $vault'] = (
        404,
        {'error': 'No vault', 'code': 'VAULT_MISSING'},
      );
      server.instead['GET $vault/retired'] = (
        200,
        {
          'items': [
            {
              'kid': kept!.keys!.split('.').first,
              'epoch': end['epoch'],
              'seal': end['retiredSeal'],
            },
          ],
          'total': 1,
        },
      );
      server.change = (request, body) {
        if (request == 'GET /api/v1/me') {
          (body['data'] as JsonMap)['encrypted'] = false;
        }
        return body;
      };
      server.sent.clear();
      final group = (await ada.groups.list()).single;
      await ada.groups.update(group.id, const GroupInput(name: 'Second'));
      ada.container.invalidate(sealedSyncProvider);
      await ada.container.read(sessionProvider.notifier).refresh();
      for (var i = 0; i < 2; i++) {
        await expectLater(
          ada.sync(),
          throwsA(isA<ApiError>().having((e) => e.code, 'code', 'VAULT_Ended')),
        );
      }
      expect(ada.mode, AppMode.encrypted);
      expect(ada.state.waiting, greaterThan(0));
      expect(server.sent.map((r) => r.$1), everyElement(startsWith('GET ')));

      // The person says no, and the server shows the vault again.
      server.instead.clear();
      server.change = null;
      await ada.sync();
      expect((await ada.groups.list()).single.name, 'Second');
      expect(ada.state.waiting, 0);
    },
    timeout: const Timeout(Duration(minutes: 3)),
  );
}
