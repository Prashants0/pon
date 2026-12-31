# Introducing Tovi

## Short announcement

Meet Tovi, an experimental compiler for a subset of Rust. In our benchmark, it built
3,000 generated functions in 6.9 ms. After an edit, the next result took about 3.1 ms.

Try the examples, break something, and send us the smallest program where Tovi and rustc disagree.

https://github.com/Prashants0/tovi

## A demo you can record

Start in the repo after [installation](../README.md#start). Keep the terminal and editor side by side.

1. Run `tovi run examples/hello.tovi`. The program reports that 27 takes 111 steps.
2. Change the test to `assert_eq!(collatz(27), 110);` and run `tovi test examples/hello.tovi`.
3. Correct the expected value to 111 and repeat the test. Show the passing result.
4. Undo the demo edit. End with the [repository link](https://github.com/Prashants0/tovi).

When quoting [recorded timings](../README.md#speed), name the workload and link to the [measurement notes](DESIGN.md).
The demo is a separate, much smaller program.

## Pip the swift

<img src="../assets/pip.png" width="260" alt="Pip flying with wings spread and the Tovi mark on an ivory bib">

Pip is Tovi’s mascot. A swift can turn in a tight space, just as Tovi can respond to a small edit.
Use the [transparent PNG](../assets/pip.png) for posts or the [vector artwork](../assets/pip.svg) for new poses.

Keep the forked tail, two swept crest feathers, ivory face and small T on the chest.
Use Pip on launch cards, stickers and tutorials. Keep the simpler T icon for tiny spaces.

## Logo and artwork

Use the [vector mark](../assets/icon.svg) for print and scalable graphics, the
[256 px icon](../assets/icon.png) for avatars and the [1280 × 640 card](../assets/launch.png)
for the launch post. Edit the [card source](../assets/launch.svg) to change its copy.

To redraw the icon, use a 100-unit square with 24-unit corner radii in vermilion
`#FF5B38`. Draw a heavy forward-leaning T in ink `#161728`. Give it a wide crossbar,
a diagonal cut at the right tip and a short ivory `#FFF8E9` wedge beside the stem.
Keep the wedge separate. Use flat fills. Check the silhouette at 16 px and leave at
least a fifth of the icon width clear around it. Set **Tovi** in bold sans serif.

Write **Tovi** in prose, `tovi` at the terminal, `.tovi` for source files,
`tovi_*` for internal crates and `TOVI_*` for environment variables.
