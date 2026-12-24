# A page that models can write

One file with Markdown, components and JavaScript, like MDX with React. `compile.mjs` turns it into a Craft template, and into code for the sandbox if it has logic. [GUIDE.md](GUIDE.md) is all that a model gets.

This is a first version, kept for its measurements. The plan is to output plain A2UI instead, and to use Craft only for components that the catalog lacks.

## What we measured

Two models each wrote the same 12 screens in both formats, once, without running anything. `writing/screens.mjs` has the screens and the checks that use them. `writing/samples` has what the models wrote.

|                              | Page          | Craft and a JavaScript file |
| ---------------------------- | ------------- | --------------------------- |
| Mid-size model, screens work | 12 of 12      | 12 of 12                    |
| Small model, screens work    | 12 of 12      | 9 of 12                     |
| Characters, all 12 screens   | 12,700-12,900 | 18,000-18,500               |
| Words in the guide           | 372           | 1,923                       |
| Compile, median              | 1.4-1.9 ms    | None                        |
| Open, median                 | 2.9-3.0 ms    | 1.7 ms                      |
| Tap to updated, median       | 0.5 ms        | 0.1 ms                      |

1. The mid-size model's pages first passed 8 of 12. Two of the causes were faults in the compiler and one was in the checks, and none was in the pages. The other three samples ran after those fixes.
2. The small model's mistakes in Craft were a missing quote in `align: center`, twice, and a text field whose value was kept in two places.
3. Times are for the 9 screens that work in all four samples, in Node on one x86-64 Linux server, without drawing. Tools answer at once.

One attempt for each screen is a small test. Nothing here ran on a phone, and nobody judged how the screens look.

## Run it

```sh
(cd craft-engine && ./web/build.sh)
cd research/craft_author
npm install
npm test
node writing/check.mjs writing/samples/*
node writing/speed.mjs writing/samples/*
```
