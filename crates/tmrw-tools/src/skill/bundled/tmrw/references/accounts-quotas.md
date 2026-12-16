# Accounts and quotas

- `tmrw login`, `tmrw auth list|status|default|failover|autopilot|import|logout` manage the
  provider accounts (Anthropic OAuth, OpenAI, Gemini, compatible endpoints).
- Failover moves a session to another account when one hits its limit.
- Anthropic accounts have a 5-hour and a 7-day window; `tmrw usage` shows how full they are.
- The pilot slows down from 85 % to 95 % of the 7-day window of the account, and pauses at 95 % with
  the date it resumes; it never spends the part reserved for the person (`autopilot.quotaBudget`).
- Other settings: `account`, `autopilot.dayBudget`, `autopilot.hours`, `autopilot.offHoursBudget`.
