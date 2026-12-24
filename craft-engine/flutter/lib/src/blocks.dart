// Copyright 2024 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

// The building blocks of examples/flight_card/blocks.json, as Material
// widgets. A prop that is missing or malformed gets a default.

import 'package:flutter/rendering.dart';
import 'package:material_ui/material_ui.dart';

import 'view.dart';

/// The building blocks, for an app that registers their metadata as `core`.
const Map<String, CraftBlock> coreBlocks = {
  'core::Row': _row,
  'core::Column': _column,
  'core::Box': _box,
  'core::Text': _text,
  'core::Icon': _icon,
  'core::Divider': _divider,
  'core::Button': _button,
  'core::TextInput': _textInput,
  'core::LazyList': _lazyList,
};

// Values.

/// A length in logical pixels: finite and not negative.
double? _length(Object? value) =>
    value is num && value.isFinite && value >= 0 ? value.toDouble() : null;

/// `#RRGGBB` or `#AARRGGBB`.
Color? _color(Object? value) {
  if (value is! String || !_hexColor.hasMatch(value)) return null;
  final digits = value.substring(1).padLeft(8, 'F');
  return Color(int.parse(digits, radix: 16));
}

final _hexColor = RegExp(r'^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$');

/// One length for all sides, `[vertical, horizontal]`, or
/// `[top, end, bottom, start]`.
EdgeInsetsGeometry _insets(Object? value) {
  final sides = [
    for (final side in value is List<Object?> ? value : [value]) _length(side),
  ];
  return switch (sides) {
    [final all?] => EdgeInsets.all(all),
    [final v?, final h?] => EdgeInsets.symmetric(vertical: v, horizontal: h),
    [final top?, final end?, final bottom?, final start?] =>
      EdgeInsetsDirectional.fromSTEB(start, top, end, bottom),
    _ => EdgeInsets.zero,
  };
}

/// A string as it is, and a number as templates show it: 1.0 is `1`.
String _display(Object? value) => switch (value) {
  final double n when n == n.roundToDouble() && n.abs() < 1e15 =>
    '${n.round()}',
  String() || num() || bool() => '$value',
  _ => '',
};

// Layout.

const _mainAxisAlignments = {
  'center': MainAxisAlignment.center,
  'end': MainAxisAlignment.end,
  'spaceBetween': MainAxisAlignment.spaceBetween,
  'spaceAround': MainAxisAlignment.spaceAround,
  'spaceEvenly': MainAxisAlignment.spaceEvenly,
};

const _crossAxisAlignments = {
  'center': CrossAxisAlignment.center,
  'end': CrossAxisAlignment.end,
  'stretch': CrossAxisAlignment.stretch,
};

/// As wide as its children.
Widget _row(BuildContext context, CraftProps props) {
  final row = _flex(props, Axis.horizontal);
  // Rows seldom have a height to stretch to, so stretch to the tallest child.
  return row.crossAxisAlignment == CrossAxisAlignment.stretch
      ? IntrinsicHeight(child: row)
      : row;
}

/// As wide as it can be.
Widget _column(BuildContext context, CraftProps props) {
  final column = _flex(props, Axis.vertical);
  return _Fill(
    child: column.crossAxisAlignment == CrossAxisAlignment.stretch
        ? IntrinsicWidth(child: column)
        : column,
  );
}

Flex _flex(CraftProps props, Axis direction) => Flex(
  direction: direction,
  mainAxisSize: MainAxisSize.min,
  mainAxisAlignment:
      _mainAxisAlignments[props['mainAxisAlignment']] ??
      MainAxisAlignment.start,
  crossAxisAlignment:
      _crossAxisAlignments[props['crossAxisAlignment']] ??
      CrossAxisAlignment.start,
  spacing: _length(props['gap']) ?? 0,
  children: direction == Axis.horizontal
      ? _wrapLastText(props.children('children'))
      : props.children('children'),
);

/// Lets the last text of a row wrap, where Flutter would let it overflow. A
/// growing Box takes the room that is left instead, if there is one.
List<Widget> _wrapLastText(List<CraftNode> children) {
  final last = children.lastIndexWhere((c) => c.type == 'core::Text');
  if (last < 0 || children.any((c) => _flexOf(c.props) != null)) {
    return children;
  }
  return [
    for (final (i, child) in children.indexed)
      i == last ? Flexible(key: child.key, child: child) : child,
  ];
}

int? _flexOf(CraftProps props) => switch (props['flex']) {
  final int flex when flex > 0 => flex,
  _ => null,
};

Widget _box(BuildContext context, CraftProps props) {
  final flex = _flexOf(props);
  final parent = flex == null ? null : _parentAxis(context);
  final (width, height) = (props['width'], props['height']);
  final (borderWidth, borderColor) = switch (props['border']) {
    final Map<String, Object?> border => (
      _length(border['width']) ?? 0,
      _color(border['color']),
    ),
    final width => (_length(width) ?? 0, null),
  };

  Widget box = Padding(
    padding: _insets(props['padding']).add(EdgeInsets.all(borderWidth)),
    // An Align with no factor fills the space, and with 1 hugs its child.
    child: Align(
      alignment: AlignmentDirectional.topStart,
      widthFactor: width == 'fill' || parent == Axis.horizontal ? null : 1,
      heightFactor: height == 'fill' || parent == Axis.vertical ? null : 1,
      child: props.child('child'),
    ),
  );
  final color = _color(props['color']);
  if (color != null || borderWidth > 0) {
    box = DecoratedBox(
      decoration: BoxDecoration(
        color: color,
        borderRadius: BorderRadius.circular(
          _length(props['cornerRadius']) ?? 0,
        ),
        border: borderWidth == 0
            ? null
            : Border.all(
                width: borderWidth,
                color:
                    borderColor ?? Theme.of(context).colorScheme.outlineVariant,
              ),
      ),
      child: box,
    );
  }
  box = SizedBox(
    width: parent == Axis.horizontal ? null : _length(width),
    height: parent == Axis.vertical ? null : _length(height),
    child: box,
  );
  // Loose, because a tight one fails in a parent without a maximum size.
  return parent == null ? box : Flexible(flex: flex!, child: box);
}

/// The axis of the Row or Column that lays out this widget, or null if
/// something else does, where `flex` means nothing.
Axis? _parentAxis(BuildContext context) {
  Axis? axis;
  context.visitAncestorElements((ancestor) {
    if (ancestor is! RenderObjectElement) return true;
    if (ancestor.widget case final Flex flex) axis = flex.direction;
    return false;
  });
  return axis;
}

/// Gives its child the greatest width there is. Where there is no limit, such
/// as in a Row, the child gets [otherwise], or chooses.
class _Fill extends SingleChildRenderObjectWidget {
  const _Fill({this.otherwise, super.child});

  final double? otherwise;

  @override
  _RenderFill createRenderObject(BuildContext context) =>
      _RenderFill(otherwise);

  @override
  void updateRenderObject(BuildContext context, _RenderFill renderObject) {}
}

class _RenderFill extends RenderProxyBox {
  _RenderFill(this._otherwise);

  final double? _otherwise;

  BoxConstraints _fill(BoxConstraints constraints) => constraints.tighten(
    width: constraints.hasBoundedWidth ? constraints.maxWidth : _otherwise,
  );

  @override
  Size computeDryLayout(BoxConstraints constraints) =>
      super.computeDryLayout(_fill(constraints));

  @override
  double? computeDryBaseline(
    BoxConstraints constraints,
    TextBaseline baseline,
  ) => super.computeDryBaseline(_fill(constraints), baseline);

  @override
  void performLayout() {
    child!.layout(_fill(constraints), parentUsesSize: true);
    size = child!.size;
  }
}

/// The width or height of a list or text field where nothing limits it.
const _fallbackExtent = 200.0;

Widget _lazyList(BuildContext context, CraftProps props) {
  final builder = props.builder('builder');
  final items = switch (props['items']) {
    final List<Object?> items when builder != null => items,
    _ => const <Object?>[],
  };
  final keys = _itemKeys(items);
  final gap = _length(props['gap']) ?? 0;
  final height = _length(props['height']);
  return LimitedBox(
    maxHeight: height ?? _fallbackExtent,
    child: _Fill(
      otherwise: _fallbackExtent,
      child: SizedBox(
        height: height,
        child: ListView.separated(
          // Not the scroll view of the page.
          primary: false,
          padding: EdgeInsets.zero,
          itemCount: items.length,
          itemBuilder: (_, i) => builder!(keys[i], items[i]),
          separatorBuilder: (_, _) => SizedBox(height: gap),
        ),
      ),
    ),
  );
}

/// The `id` of each item, or their indexes if some item has none or two are
/// equal. An id keeps a row's state when the list changes around it.
List<Object> _itemKeys(List<Object?> items) {
  final ids = {
    for (final item in items)
      if (item case {'id': final Object id} when id is String || id is int) id,
  };
  return ids.length == items.length
      ? ids.toList()
      : List.generate(items.length, (i) => i);
}

// Content.

/// Font size, line height and weight.
const _textVariants = {
  'display': (36.0, 44.0, FontWeight.w400),
  'title': (20.0, 28.0, FontWeight.w600),
  'body': (16.0, 24.0, FontWeight.w400),
  'label': (14.0, 20.0, FontWeight.w500),
  'caption': (12.0, 16.0, FontWeight.w400),
};

TextStyle _textStyle(Object? variant, {Color? color}) {
  final (size, height, weight) =
      _textVariants[variant] ?? _textVariants['body']!;
  return TextStyle(
    fontSize: size,
    height: height / size,
    fontWeight: weight,
    letterSpacing: 0,
    color: color,
  );
}

Widget _text(BuildContext context, CraftProps props) {
  final text = Text(
    _display(props['text']),
    style: _textStyle(props['variant'], color: _color(props['color'])),
  );
  return switch (props['level']) {
    final int level when level >= 1 && level <= 6 => Semantics(
      header: true,
      headingLevel: level,
      child: text,
    ),
    _ => text,
  };
}

/// The icons that the flight card uses, and a few common ones.
const _icons = {
  'add': Icons.add,
  'arrowBack': Icons.arrow_back,
  'arrowForward': Icons.arrow_forward,
  'check': Icons.check,
  'close': Icons.close,
  'delete': Icons.delete,
  'edit': Icons.edit,
  'error': Icons.error,
  'event': Icons.event,
  'favorite': Icons.favorite,
  'home': Icons.home,
  'info': Icons.info,
  'locationOn': Icons.location_on,
  'menu': Icons.menu,
  'person': Icons.person,
  'search': Icons.search,
  'send': Icons.send,
  'settings': Icons.settings,
  'share': Icons.share,
  'star': Icons.star,
  'warning': Icons.warning,
};

/// An unknown name leaves an empty space of the icon's size.
Widget _icon(BuildContext context, CraftProps props) => Icon(
  _icons[props['name']],
  size: _length(props['size']) ?? 24,
  color: _color(props['color']),
  semanticLabel: props.string('label'),
);

Widget _divider(BuildContext context, CraftProps props) {
  final thickness = _length(props['thickness']) ?? 1;
  final line = ColoredBox(
    color: _color(props['color']) ?? Theme.of(context).dividerColor,
  );
  return props['axis'] == 'vertical'
      ? SizedBox(width: thickness, child: line)
      : _Fill(
          child: SizedBox(height: thickness, child: line),
        );
}

// Controls. Each is disabled when it has no handler.

const _controlHeight = 40.0;

/// Material controls need a Material above them, which the app may not have.
Widget _onMaterial(BuildContext context, Widget child) =>
    Material.maybeOf(context) == null
    ? Material(type: MaterialType.transparency, child: child)
    : child;

Widget _button(BuildContext context, CraftProps props) {
  final onPressed = props.handler('onPressed');
  final label = props.string('label');
  Widget content = props.child('child') ?? const SizedBox.shrink();
  if (label != null) {
    content = Semantics(label: label, excludeSemantics: true, child: content);
  }
  const style = ButtonStyle(
    minimumSize: WidgetStatePropertyAll(Size.square(_controlHeight)),
    padding: WidgetStatePropertyAll(
      EdgeInsets.symmetric(vertical: 8, horizontal: 16),
    ),
    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
    visualDensity: VisualDensity.standard,
  );
  final make = switch (props['variant']) {
    'tonal' => FilledButton.tonal,
    'outlined' => OutlinedButton.new,
    'text' => TextButton.new,
    _ => FilledButton.new,
  };
  return _onMaterial(
    context,
    make(onPressed: onPressed, style: style, child: content),
  );
}

Widget _textInput(BuildContext context, CraftProps props) {
  final onChanged = props.handler('onChanged');
  return _onMaterial(
    context,
    _Fill(
      otherwise: _fallbackExtent,
      child: _TextInput(
        value: _display(props['value']),
        label: props.string('label'),
        placeholder: props.string('placeholder'),
        onChanged: onChanged == null
            ? null
            : (text) => onChanged({'value': text}),
      ),
    ),
  );
}

class _TextInput extends StatefulWidget {
  const _TextInput({
    required this.value,
    required this.label,
    required this.placeholder,
    required this.onChanged,
  });

  final String value;
  final String? label;
  final String? placeholder;
  final ValueChanged<String>? onChanged;

  @override
  State<_TextInput> createState() => _TextInputState();
}

class _TextInputState extends State<_TextInput> {
  late final _controller = TextEditingController(text: widget.value);

  @override
  void didUpdateWidget(_TextInput old) {
    super.didUpdateWidget(old);
    // The value usually comes back as it was typed. Setting it again would
    // move the caret, and break off an input method in the middle of a word.
    if (widget.value != old.value && widget.value != _controller.text) {
      _controller.value = TextEditingValue(
        text: widget.value,
        selection: TextSelection.collapsed(offset: widget.value.length),
      );
    }
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: 4,
    children: [
      // The field below has the same label for screen readers.
      if (widget.label case final label?)
        ExcludeSemantics(child: Text(label, style: _textStyle('label'))),
      MergeSemantics(
        child: Semantics(
          label: widget.label,
          child: TextField(
            controller: _controller,
            enabled: widget.onChanged != null,
            onChanged: widget.onChanged,
            style: _textStyle('body'),
            decoration: InputDecoration(
              isDense: true,
              contentPadding: const EdgeInsets.symmetric(
                horizontal: 12,
                vertical: 8,
              ),
              constraints: const BoxConstraints(minHeight: _controlHeight),
              border: const OutlineInputBorder(),
              hintText: widget.placeholder,
            ),
          ),
        ),
      ),
    ],
  );
}
