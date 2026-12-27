# The Information tab

The **Information** tab, beside **Settings**, edits what is known about the
roll and the selected frame: camera, lenses, film, development, dates,
places, notes. It is saved in `roll.toml`, printed on the
[contact sheet](contact-sheet.md) and written into each positive as XMP.
<kbd>Ctrl</kbd>+<kbd>2</kbd> opens it from anywhere, ready to type in its
first field; <kbd>Ctrl</kbd>+<kbd>1</kbd>, even while typing, goes back to
the settings.

![The Information tab](images/information.webp)
*The roll's information, then the frame's: its fields show the roll's value faintly.*

The roll's fields are in groups: **Shooting**, **Film**, **Development**,
**Notes**. The last two are folded at first; folded, a group still shows in a
line what it has.

**As the last roll** fills in the camera and the film, where they are empty, from
the roll opened before this one. Your earlier rolls help with the rest: under **Camera**, **Lenses**, **Film**,
**Filters**, **Format**, **Author**, **Developer**, **Dilution** and **Lab**, a
list shows what they had, the latest roll first. Click a line, or take it with
<kbd>↓</kbd> then <kbd>Enter</kbd>; type a few letters to shorten the list, or
something else to ignore it. A name with a mistake goes from the list once it is
corrected in its roll.

A frame's field shows the roll's value faintly until the frame sets its
own. With [several frames selected](light-table.md#several-frames-at-once),
what you type is written for each of them; a field that differs among them
is empty ("different values") and stays as it is until you type in it. Lists (lenses, filters) are comma-separated. The file keeps its
comments and layout, so it can be edited by hand too: its fields are in
[roll.toml](roll-information.md). The language printed
on the contact sheet is chosen [in the Export tab](contact-sheet.md#in-the-interface).
