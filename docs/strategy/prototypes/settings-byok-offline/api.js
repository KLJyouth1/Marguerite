(function attachApiStubs(global) {
  'use strict';

  const namespace = global.MargueriteDemo = global.MargueriteDemo || {};
  const DB = namespace.DB;

  function delay(milliseconds) {
    return new Promise(resolve => global.setTimeout(resolve, milliseconds));
  }

  function clone(value) {
    return JSON.parse(JSON.stringify(value));
  }

  function scenarioPayload(scenarioId) {
    const scenario = DB.billingScenarios.find(item => item.id === scenarioId);
    if (!scenario) throw new Error('未知的可比性演示场景');
    const runs = clone(DB.runs);
    runs.direct.checksPassed = scenario.directChecksPassed;
    return clone({
      scenario,
      runs,
      rubric: DB.challenge.rubric,
      challenge: {
        id: DB.challenge.id,
        title: DB.challenge.title,
        engine: DB.challenge.engine,
      },
    });
  }

  const api = {
    // TODO: replace with the local deterministic challenge runner; never a model endpoint.
    async runOfflineTrial(challengeId) {
      await delay(900);
      if (challengeId !== DB.challenge.id) throw new Error('试做夹具不可用');
      return clone({
        challenge: DB.challenge,
        run: DB.offlineRun,
        evidence: DB.evidence,
      });
    },

    // TODO: replace with a read-only usage ledger query for the same task and rubric.
    async getBillingScenario(scenarioId) {
      await delay(260);
      return scenarioPayload(scenarioId);
    },

    // TODO: replace with an explicitly authorized A/B rerun returning fresh usage records.
    async rerunComparison({ scenarioId, authorized }) {
      if (!authorized) throw new Error('复跑前需要明确授权');
      await delay(850);
      return scenarioPayload(scenarioId);
    },
  };

  namespace.api = api;
})(window);
