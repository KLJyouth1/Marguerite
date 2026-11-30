import path from 'node:path'


class ThreeStateReporter {
  constructor(options = {}) {
    this.tests = new Map()
    this.strict = options.strict !== false
  }

  onStepBegin(test, _result, step) {
    const current = this.tests.get(test.id) ?? { sawAssertion: false }
    if (step.category === 'expect') current.sawAssertion = true
    this.tests.set(test.id, current)
  }

  onTestEnd(test, result) {
    const previous = this.tests.get(test.id) ?? { sawAssertion: false }
    let state = 'UNVERIFIED'
    if (result.status === 'skipped') {
      // 显式 skip（如 OPENSQUILLA_E2E_LIVE 未开启的联网用例）单列一档：
      // 它既不是通过，也不该被算成「跑到一半没断言」的 UNVERIFIED，
      // 否则任何一条按设计跳过的用例都会让整道闸门永久变红。
      state = 'SKIPPED'
    } else if (result.status === 'passed' && previous.sawAssertion) {
      state = 'PASS'
    } else if (result.status !== 'passed') {
      // 失败判定不再要求「已经跑过 expect」：setup 超时/浏览器崩溃在第一条断言
      // 之前就挂掉时，旧逻辑会把它记成 UNVERIFIED（不计入 FAILED），等于把失败
      // 洗成「未验证」。非 passed 且非 skipped 一律 FAILED，门禁只许收紧。
      state = 'FAILED'
    }
    this.tests.set(test.id, { ...previous, state })

    const file = path.relative(process.cwd(), test.location.file)
    console.log(`${state} ${file}:${test.location.line}:${test.location.column} ${test.title}`)
    for (const output of result.stdout ?? []) process.stdout.write(output.toString())
    const error = result.error ?? result.errors?.[0]
    if (state !== 'PASS' && state !== 'SKIPPED' && error?.message) {
      console.log(error.message.split('\n').slice(0, 5).map(line => `  ${line}`).join('\n'))
    }
  }

  onEnd() {
    const states = [...this.tests.values()].map(test => test.state)
    const pass = states.filter(state => state === 'PASS').length
    const failed = states.filter(state => state === 'FAILED').length
    const unverified = states.filter(state => state === 'UNVERIFIED').length
    const skipped = states.filter(state => state === 'SKIPPED').length
    const denominator = pass + failed
    const rate = denominator === 0 ? 'N/A' : `${(pass / denominator * 100).toFixed(2)}%`

    console.log(`SUMMARY PASS=${pass} FAILED=${failed} UNVERIFIED=${unverified} SKIPPED=${skipped}`)
    console.log(`PASS_RATE=${pass}/(${pass}+${failed})=${rate} (UNVERIFIED/SKIPPED excluded)`)
    console.log('UNVERIFIED is neither failure nor pass. SKIPPED never counts as pass.')
    if (this.strict && (unverified > 0 || failed > 0)) return { status: 'failed' }
  }
}

export default ThreeStateReporter
