---
name: chinese-official-writing
description: "Draft, revise, and audit Chinese official documents such as notices, reports, requests, replies, minutes, and speeches. Use when the user asks for 公文、通知、请示、报告、批复、纪要或正式中文材料."
when_to_use: "Chinese official docs and notices"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: low
    capabilities: []
---

# Chinese Official Writing

Produce a usable document rather than generic writing advice. Match the
requested document type, audience, authority relationship, and register.

## Workflow

1. Identify document type, issuing entity, recipient, purpose, factual basis,
   date, and required attachments. Use the user's current text as the source
   of truth.
2. If a missing detail changes the document type or authority relationship,
   resolve that single ambiguity first. Otherwise use clearly marked blanks
   such as `〔待补：成文日期〕`; do not stall the draft on routine metadata.
3. Draft with a clear title, main recipient, body, closing convention, issuing
   entity, and date when applicable. Keep one paragraph focused on one point.
4. Review terminology, factual consistency, request scope, tone, numbering,
   punctuation, and whether each requested item is actionable.

## Evidence and limits

- **Do not invent** policies, document numbers, meeting resolutions, statistics,
  quotations, dates, organizations, or official authority.
- Distinguish user-provided facts from proposed wording. Mark unverified legal
  or policy claims instead of presenting them as authoritative.
- Do not send drafts to external services. Read or write local files only when
  the user supplies a path or requests an exported document.

## Quality bar

Use concise, formal Simplified Chinese. Avoid empty slogans, exaggerated
commitments, fabricated urgency, and internet-style expressions. For 请示,
keep one request per document and separate basis, requested action, and
implementation considerations. For 报告, do not smuggle in an approval request.
For 通知, make recipients, actions, deadlines, and contact details explicit
when supplied. Preserve source facts during polishing; never silently upgrade
an informal statement into an official decision.
