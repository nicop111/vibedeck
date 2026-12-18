- **Roadmap:** `ROADMAP.md` holds milestones (`## M1: Title`) and items (`- [ ] R1: Title`): `- [ ]` open,
  `- [~]` in progress, `- [x]` done. Never reuse or renumber ids. Always keep it current:
  - When the user asks for something that no item covers, add items before you start, at the end of the
    milestone that fits, with the next free id (`vibedeck add "Short title" --milestone M1`). Questions
    and corrections of current work need none.
  - Before you work on an item, mark it as in progress (`vibedeck start R1`, which also shows in the app
    which agent works on it).
  - When an item is finished, mark it as done after its last commit (`vibedeck link R1 --done`). When
    plans change, update the affected items.
