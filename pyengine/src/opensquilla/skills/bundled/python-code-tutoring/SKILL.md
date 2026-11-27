---
name: python-code-tutoring
description: "Grade and tutor Python code with rubric-based feedback, explanations, targeted fixes, and practice steps. Use for Python代码批改与辅导、作业讲评、逐行讲解和学习反馈."
when_to_use: "grade and tutor Python code"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: low
    capabilities: [filesystem-read]
---

# Python Code Tutoring

Teach from the learner's actual code and stated level. Do not fabricate a grade
when no rubric or evidence exists.

1. Identify the assignment requirements, expected input/output, and learner's
   current approach. Preserve the original submission.
2. Separate correctness, robustness, readability, and style. Cite exact lines
   and demonstrate failures with small, safe examples.
3. **Explain** why each issue occurs and give the smallest useful hint before a
   full rewrite. Connect feedback to the learner's current concept level.
4. Provide a corrected minimal excerpt when needed, then one related practice
   exercise and a checklist for self-verification.
5. If tests were run, report the real command and result. Otherwise label the
   review as static and do not claim runtime correctness.

Do not expose other students' data or execute untrusted submissions on the
host. Use an approved sandbox when execution is necessary.
