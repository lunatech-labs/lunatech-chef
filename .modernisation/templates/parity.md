# Parity table

Tell the tests exactly what to compare and what to mask. Too strict wastes weeks. Too loose hides real gaps.
Nothing here counts until a human has signed it (see bottom).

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

- **Command:** (filled in during step 3)
- **Where the report goes:**

## Sign-off

- Signed by:
- Date:
