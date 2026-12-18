# Parity table

Tell the tests exactly what to compare and what to mask. Too strict wastes weeks. Too loose hides real gaps.
Nothing here counts until a human has signed it (see bottom).
Kept by the lead, checked by the proof hat. A change here, a new mask above all, is its own small pull request (`shared/mask-...`), signed by the client's decider and merged before the unit that needs it. It is never part of a unit's pull request.

| Interface type | Must be the same | Free to differ (mask) | Comparison method |
|---|---|---|---|
| Web pages | HTML structure and visible content | Cookies, session IDs, CSRF tokens, dates | |
| Login | Who gets in, and what they may see | Token format, signatures, hashing | |
| APIs | Fields, values, status codes | Header order, JSON key order | |
| Batch and files | Rows and fields produced | File dates, run IDs, line endings | |
| Database | Business data after each action | Technical IDs, sequences, audit columns | |
| Emails and reports | | | |

Adjust the rows to this project. Add project-specific masks below.

## Project-specific masks

| Interface ID | Field or pattern | Reason |
|---|---|---|

## How to run the parity suite

- **Verify command:** (filled in with the harness, step 3: one command that runs everything CI runs)
- **One unit only:** (how to run the parity tests of a single unit)
- **Where the report goes:**
- **Safe to run by several people at once:** yes / no (no fixed ports, no shared database)

## Sign-off

- Signed by:
- Date:
