import 'dart:async';
import 'dart:convert';
import 'dart:io';

/// A mail server that keeps what it receives, enough of SMTP for the server's
/// sign-in mails.
class Mailbox {
  Mailbox._(this._socket) {
    _socket.listen(_serve);
  }

  static Future<Mailbox> open(int port) async =>
      Mailbox._(await ServerSocket.bind(InternetAddress.loopbackIPv4, port));

  final ServerSocket _socket;
  final _clients = <Socket>[];
  final _mails = StreamController<String>.broadcast();

  static final _code = RegExp(r'\b([A-Z0-9]{4}-[A-Z0-9]{4})\b');

  /// The code of the next mail to [email]. Ask before it is sent.
  Future<String> code(String email) => _mails.stream
      .where((mail) => mail.contains(email))
      .map((mail) => _code.firstMatch(mail)?[1])
      .where((code) => code != null)
      .cast<String>()
      .first
      .timeout(const Duration(seconds: 20));

  /// Ends connections too, which the server otherwise uses for its next mail.
  Future<void> close() async {
    await _socket.close();
    for (final client in _clients) {
      client.destroy();
    }
  }

  void _serve(Socket client) {
    _clients.add(client);
    void say(String line) => client.write('$line\r\n');
    StringBuffer? mail;
    say('220 mailbox');
    client
        .cast<List<int>>()
        .transform(utf8.decoder)
        .transform(const LineSplitter())
        .listen((line) {
          final text = mail;
          if (text != null) {
            if (line != '.') {
              text.writeln(line);
              return;
            }
            mail = null;
            _mails.add('$text');
            say('250 kept');
            return;
          }
          switch (line.split(RegExp('[ :]')).first.toUpperCase()) {
            case 'DATA':
              mail = StringBuffer();
              say('354 go on');
            case 'QUIT':
              say('221 bye');
              client.close();
            default:
              say('250 ok');
          }
        }, onError: (_) => client.destroy());
  }
}
