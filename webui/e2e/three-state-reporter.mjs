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
    if (result.status === 'passed' && previous.sawAssertion) state = 'PASS'
    else if (result.status !== 'passed' && result.status !== 'skipped' && previous.sawAssertion) {
      state = 'FAILED'
    }
    this.tests.set(test.id, { ...previous, state })

    const file = path.relative(process.cwd(), test.location.file)
    console.log(`${state} ${file}:${test.location.line}:${test.location.column} ${test.title}`)
    for (const output of result.stdout ?? []) process.stdout.write(output.toString())
    const error = result.error ?? result.errors?.[0]
    if (state !== 'PASS' && error?.message) {
      console.log(error.message.split('\n').slice(0, 5).map(line => `  ${line}`).join('\n'))
    }
  }

  onEnd() {
    const states = [...this.tests.values()].map(test => test.state)
    const pass = states.filter(state => state === 'PASS').length
    const failed = states.filter(state => state === 'FAILED').length
    const unverified = states.filter(state => state === 'UNVERIFIED').length
    const denominator = pass + failed
    const rate = denominator === 0 ? 'N/A' : `${(pass / denominator * 100).toFixed(2)}%`

    console.log(`SUMMARY PASS=${pass} FAILED=${failed} UNVERIFIED=${unverified}`)
    console.log(`PASS_RATE=${pass}/(${pass}+${failed})=${rate} (UNVERIFIED excluded)`)
    console.log('UNVERIFIED is neither failure nor pass.')
    if (this.strict && unverified > 0) process.exitCode = 1
  }
}

export default ThreeStateReporter
