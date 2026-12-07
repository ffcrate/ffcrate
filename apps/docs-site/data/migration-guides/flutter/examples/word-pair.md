# Generate the next word pair

Port the Next button and name card from the first Flutter codelab. Inject the generator so both screens can use the same test pairs.

## Flutter {#upstream}

```dart word_pair.dart
import 'package:flutter/material.dart';

class WordPairCard extends StatefulWidget {
  const WordPairCard({super.key, required this.initial, required this.nextPair});

  final String initial;
  final String Function() nextPair;

  @override
  State<WordPairCard> createState() => _WordPairCardState();
}

class _WordPairCardState extends State<WordPairCard> {
  late String name = widget.initial;

  @override
  Widget build(BuildContext context) {
    return Column(children: [
      Card(child: Padding(padding: const EdgeInsets.all(16), child: Text(name))),
      FilledButton(
        onPressed: () => setState(() => name = widget.nextPair()),
        child: const Text('Next'),
      ),
    ]);
  }
}
```

## FFCrate {#ffcrate}

Store the current pair in a hook and ask the supplied generator for a new value on press. The original codelab uses a random generator and later shares favorites between screens. When moving the favorites step, keep them in a common model keyed by the pair.

{{example tutorial:word-pair}}

## Verification {#verify}

- Use a deterministic generator. Check that each press produces exactly one next pair and a layout change keeps the current pair.

[Google Codelabs · Your first Flutter app](https://codelabs.developers.google.com/codelabs/flutter-codelab-first)
