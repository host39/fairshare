import 'dart:io';

import 'package:code_assets/code_assets.dart';
import 'package:hooks/hooks.dart';

const _crate = 'fairshare-vault';

/// Compiles the crate with Cargo for the phone or computer the app is built for. The browser loads
/// the WebAssembly that `scripts/build-vault.sh` makes instead.
Future<void> main(List<String> args) => build(args, (input, output) async {
  if (!input.config.buildCodeAssets) return;
  final code = input.config.code;
  final triple = _triple(code);
  final root = Directory.fromUri(input.packageRoot).parent.parent.uri;
  final cargo = await Process.run(
    'cargo',
    ['build', '--release', '--locked', '-p', _crate, '--target', triple],
    workingDirectory: root.toFilePath(),
    environment: _android(code, triple),
  );
  if (cargo.exitCode != 0) {
    throw BuildError(
      message:
          'Cargo could not build $_crate for $triple. It needs Rust '
          '(https://rustup.rs) and `rustup target add $triple`.\n'
          '${cargo.stderr}',
    );
  }
  final library = code.targetOS.dylibFileName('fairshare_vault');
  output.assets.code.add(
    CodeAsset(
      package: input.packageName,
      name: 'src/native.dart',
      linkMode: DynamicLoadingBundled(),
      file: root.resolve('target/$triple/release/$library'),
    ),
  );
  output.dependencies.addAll([
    root.resolve('Cargo.toml'),
    root.resolve('Cargo.lock'),
    input.packageRoot.resolve('Cargo.toml'),
    await for (final file in Directory.fromUri(
      input.packageRoot.resolve('src/'),
    ).list(recursive: true))
      if (file is File) file.uri,
  ]);
});

String _triple(CodeConfig code) =>
    switch ((code.targetOS, code.targetArchitecture)) {
      (OS.android, Architecture.arm64) => 'aarch64-linux-android',
      (OS.android, Architecture.arm) => 'armv7-linux-androideabi',
      (OS.android, Architecture.x64) => 'x86_64-linux-android',
      (OS.iOS, Architecture.arm64)
          when code.iOS.targetSdk == IOSSdk.iPhoneSimulator =>
        'aarch64-apple-ios-sim',
      (OS.iOS, Architecture.arm64) => 'aarch64-apple-ios',
      (OS.iOS, Architecture.x64) => 'x86_64-apple-ios',
      (OS.linux, Architecture.x64) => 'x86_64-unknown-linux-gnu',
      (OS.linux, Architecture.arm64) => 'aarch64-unknown-linux-gnu',
      (OS.macOS, Architecture.arm64) => 'aarch64-apple-darwin',
      (OS.macOS, Architecture.x64) => 'x86_64-apple-darwin',
      (final os, final architecture) => throw UnsupportedError(
        '$_crate has not been built for $os on $architecture.',
      ),
    };

/// Cargo links Android libraries with the NDK that Flutter found.
Map<String, String> _android(CodeConfig code, String triple) {
  if (code.targetOS != OS.android) return const {};
  final compiler = code.cCompiler?.compiler;
  if (compiler == null) {
    throw BuildError(message: 'Install the Android NDK to build $_crate.');
  }
  // The NDK names its 32-bit linker differently from Rust.
  final name = triple.replaceFirst('armv7-', 'armv7a-');
  final linker = compiler.resolve(
    '$name${code.android.targetNdkApi}-clang${Platform.isWindows ? '.cmd' : ''}',
  );
  final key = triple.toUpperCase().replaceAll('-', '_');
  return {
    'CARGO_TARGET_${key}_LINKER': linker.toFilePath(),
    // Devices with 16 KB memory pages.
    'CARGO_TARGET_${key}_RUSTFLAGS': '-Clink-arg=-Wl,-z,max-page-size=16384',
  };
}
