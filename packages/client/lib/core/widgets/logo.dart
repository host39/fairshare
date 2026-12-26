import 'package:material_ui/material_ui.dart';

/// The app mark, drawn like docs/brand/logo/svg/split-spends-icon.svg: two
/// overlapping coins, in the colours of split-spends-icon-on-dark.svg on dark
/// backgrounds.
class AppLogo extends StatelessWidget {
  const AppLogo({super.key, this.size = 48});

  final double size;

  @override
  Widget build(BuildContext context) {
    final dark = Theme.of(context).brightness == Brightness.dark;
    return Semantics(
      label: 'Fairshare',
      image: true,
      child: CustomPaint(
        size: Size.square(size),
        painter: dark
            ? const _LogoPainter(Color(0xFFFFFFFF), Color(0xFF9DEBCF))
            : const _LogoPainter(Color(0xFF0E7C66), Color(0xFF3CC79A)),
      ),
    );
  }
}

class _LogoPainter extends CustomPainter {
  const _LogoPainter(this.back, this.front);

  final Color back;
  final Color front;

  // Geometry of the kit's SVG, whose view box is 98 units from (15, 15).
  static const _grid = 98.0;
  static const _origin = 15.0;
  static const _left = Offset(48, 64);
  static const _right = Offset(80, 64);
  static const _radius = 30.0;
  static const _cut = 34.0;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / _grid);
    canvas.translate(-_origin, -_origin);
    Path circle(Offset center, double radius) =>
        Path()..addOval(Rect.fromCircle(center: center, radius: radius));
    canvas.drawPath(
      Path.combine(
        PathOperation.difference,
        circle(_left, _radius),
        circle(_right, _cut),
      ),
      Paint()..color = back,
    );
    canvas.drawCircle(_right, _radius, Paint()..color = front);
  }

  @override
  bool shouldRepaint(_LogoPainter oldDelegate) =>
      back != oldDelegate.back || front != oldDelegate.front;
}
