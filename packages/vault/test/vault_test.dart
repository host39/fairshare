@TestOn('vm')
library;

import 'dart:typed_data';

import 'package:splitspends_vault/vault.dart';
import 'package:test/test.dart';

const id = '0b51c1ba-9f6c-4f0b-8f43-5a6f5d2f3a01';

void main() {
  test('answers across the C boundary', () async {
    final made = await askVault('createVault', {
      'passphrase': 'correct horse battery',
      'start': 1,
    });
    final {'keys': Object? keys} = made.value! as Map<String, Object?>;
    final holder = {'keys': keys};
    final sealed = askVaultNow('seal', {
      'holder': holder,
      'records': [
        {'id': id, 'value': 'Café ☕'},
      ],
    });
    final opened = askVaultNow('open', {
      'holder': holder,
      'records': sealed.value,
    });
    expect(opened.value, [
      {'id': id, 'value': 'Café ☕'},
    ]);

    final picture = Uint8List.fromList(List.generate(200000, (i) => i % 251));
    final input = {'holder': holder, 'id': id};
    final file = await askVault('sealFile', input, data: picture);
    expect(file.data, isNot(picture));
    final back = await askVault('openFile', input, data: file.data);
    expect(back.data, picture);
  });

  test('names what went wrong', () {
    expect(
      () => askVaultNow('createVault', {'passphrase': 'short', 'start': 1}),
      throwsA(
        isA<VaultException>().having((e) => e.name, 'name', 'WeakPassphrase'),
      ),
    );
  });
}
