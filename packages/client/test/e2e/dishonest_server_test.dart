// What an encrypted account takes from a server that lies, see
// scripts/ci/app-e2e.sh.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:sembast/sembast.dart';

import 'package:splitspends/core/models/json.dart';
import 'package:splitspends/core/sealed/providers.dart';
import 'package:splitspends/core/sealed/vault_error.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/features/groups/domain/group.dart';
import 'package:splitspends/features/invites/domain/invite.dart';

import 'device.dart';
import 'mailbox.dart';
import 'meddler.dart';

void main() {
  final url = Platform.environment['SPLITSPENDS_E2E_URL'];
  final smtp = Platform.environment['SPLITSPENDS_E2E_SMTP'];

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
      final request = (await (await ada.sharing).requests(group.id)).single;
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
}
