<template>
  <div class="control-stage mcp-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('mcp.page.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('mcp.page.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <button class="btn btn--ghost" :disabled="busy" @click="loadAll">
          <Icon name="refresh" :size="16" /><span>{{ t('mcp.page.refresh') }}</span>
        </button>
        <button class="btn btn--primary" @click="openAdd">
          <Icon name="plus" :size="16" /><span>{{ t('mcp.page.addServer') }}</span>
        </button>
      </div>
    </header>

    <section v-if="serversError" class="mcp-error">{{ serversError }}</section>

    <div class="mcp-toolbar">
      <label class="mcp-search">
        <Icon name="search" :size="15" />
        <input v-model="serverSearch" type="search" :placeholder="t('mcp.page.searchPlaceholder')" />
      </label>
      <div class="mcp-chips" role="group" :aria-label="t('mcp.page.filterLabel')">
        <button
          v-for="f in serverFilters"
          :key="f.id"
          type="button"
          class="mcp-chip"
          :class="{ 'is-active': serverFilter === f.id }"
          @click="serverFilter = f.id"
        >{{ t(f.labelKey) }}</button>
      </div>
      <span v-if="enabledCount !== null" class="mcp-count">{{ t('mcp.page.enabledCount', { enabled: enabledCount, total: servers.length }) }}</span>
    </div>

    <!-- 同屏真相：托管服务器与插件 MCP 进程必须一起汇总。
         只按 servers 判空会把「已有插件进程在跑」误报成「未配置任何 MCP 服务器」。 -->
    <div class="mcp-summary" data-testid="mcp-servers-summary">
      {{ t('mcp.page.serversSummary', {
        configured: servers.length,
        declared: pluginRows.length,
        connected: connectedPluginCount,
      }) }}
    </div>

    <!-- ① 服务器列表 -->
    <section class="mcp-card">
      <div class="mcp-card__head">
        <div class="mcp-card__title">{{ t('mcp.page.serversTitle') }}</div>
        <button class="btn btn--sm btn--ghost" :disabled="toolsBusy || !servers.length || hasPendingDsn" :aria-busy="toolsBusy ? 'true' : undefined" :title="!servers.length ? t('mcp.page.toolsEmpty') : (hasPendingDsn ? t('mcp.page.dsnBulkBlocked') : (toolsBusy ? t('mcp.page.probing') : ''))" @click="probeAll">
          {{ toolsBusy ? t('mcp.page.probing') : t('mcp.page.probeAll') }}
        </button>
      </div>
      <div v-if="toolsError" class="mcp-note mcp-note--err">{{ toolsError }}</div>
      <table v-if="servers.length" class="mcp-table">
        <thead>
          <tr>
            <th>{{ t('mcp.page.colName') }}</th>
            <th>{{ t('mcp.page.colTransport') }}</th>
            <th>{{ t('mcp.page.colEnabled') }}</th>
            <th>{{ t('mcp.page.colArgs') }}</th>
            <th>{{ t('mcp.page.colEnv') }}</th>
            <th>{{ t('mcp.page.colProbe') }}</th>
            <th>{{ t('mcp.page.colActions') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="s in filteredServers" :key="s.name">
            <td><b>{{ s.name }}</b></td>
            <td>
              <span class="mcp-kind">{{ s.url ? t('mcp.page.transportUrl') : t('mcp.page.transportCommand') }}</span>
              <code class="mcp-code">{{ s.url || s.command }}</code>
            </td>
            <td>
              <ControlSwitch
                :checked="s.enabled !== false"
                :aria-label="t('mcp.page.toggleAria', { name: s.name })"
                @change="value => toggleServer(s.name, value)"
              />
            </td>
            <td><code class="mcp-code">{{ (s.args || []).join(' ') || '—' }}</code></td>
            <td>
              <span v-if="(s.env || []).length" class="mcp-env">{{ (s.env || []).join(', ') }}</span>
              <span v-else class="mcp-dim">—</span>
            </td>
            <td>
              <template v-if="needsDsn(s)">
                <span class="mcp-badge">{{ t('mcp.page.dsnPending') }}</span>
                <span class="mcp-dim mcp-dsn-note">{{ t('mcp.page.dsnNotProbeable') }}</span>
              </template>
              <template v-else-if="probeState(s.name)">
                <span
                  v-if="probeState(s.name)!.ok && isTrimmed(s.name)"
                  class="mcp-badge mcp-badge--warn"
                  :title="t('mcp.page.toolsTrimmedHint', { budget: TOOL_DISPLAY_BUDGET, total: probeState(s.name)!.tools.length })"
                >{{ t('mcp.page.toolsTrimmed', { shown: TOOL_DISPLAY_BUDGET, total: probeState(s.name)!.tools.length }) }}</span>
                <span
                  v-else-if="probeState(s.name)!.ok"
                  class="mcp-badge mcp-badge--ok"
                >{{ t('mcp.page.toolCount', { n: probeState(s.name)!.count ?? probeState(s.name)!.tools.length }) }}</span>
                <span
                  v-else
                  class="mcp-badge mcp-badge--err"
                  :title="probeState(s.name)!.error || ''"
                >{{ probeState(s.name)!.code || t('mcp.page.probeFailed') }}</span>
              </template>
              <span v-else class="mcp-badge">{{ t('mcp.page.notProbed') }}</span>
            </td>
            <td class="mcp-actions">
              <button
                class="btn btn--sm btn--ghost"
                :disabled="probing[s.name] || needsDsn(s)" :aria-busy="probing[s.name] ? 'true' : undefined"
                :title="needsDsn(s) ? t('mcp.page.dsnProbeBlocked') : ''"
                @click="probeOne(s.name)"
              >
                {{ probing[s.name] ? t('mcp.page.probing') : t('mcp.page.probe') }}
              </button>
              <button class="btn btn--sm btn--ghost" @click="openEdit(s)">{{ t('mcp.page.edit') }}</button>
              <button class="btn btn--sm btn--ghost" @click="duplicateServer(s)">{{ t('mcp.page.duplicate') }}</button>
              <button class="btn btn--sm btn--ghost" @click="copyServer(s)">{{ t('mcp.page.copyJson') }}</button>
              <button class="btn btn--sm btn--ghost mcp-danger" @click="removeServer(s.name)">{{ t('mcp.page.delete') }}</button>
            </td>
          </tr>
        </tbody>
      </table>
      <EmptyState
        v-else-if="servers.length"
        icon="search"
        :icon-size="28"
        :title="t('mcp.page.filterEmptyTitle')"
        :description="t('mcp.page.filterEmptyHint')"
        test-id="mcp-empty-filter"
      />
      <EmptyState
        v-else-if="!hasConnectedPlugin"
        icon="plugin"
        :icon-size="28"
        :title="t('mcp.page.emptyTitle')"
        :description="t('mcp.page.emptyHint')"
        :action-label="t('mcp.page.addServer')"
        test-id="mcp-empty"
        @action="openAdd"
      />
      <div v-if="deleteNotice" class="mcp-note" :class="{ 'mcp-note--err': !deleteOk }">{{ deleteNotice }}</div>
    </section>

    <!-- ② 新增 / 编辑表单 -->
    <section v-if="formOpen" class="mcp-card">
      <div class="mcp-card__head">
        <div class="mcp-card__title">{{ editing ? t('mcp.page.formTitleEdit') : t('mcp.page.formTitleAdd') }}</div>
        <button class="btn btn--sm btn--ghost" @click="formOpen = false">{{ t('mcp.page.cancel') }}</button>
      </div>
      <div class="mcp-form">
        <label class="mcp-field">
          <span>{{ t('mcp.page.name') }}</span>
          <input v-model="form.name" class="mcp-input" :disabled="!!editing" :placeholder="t('mcp.page.namePlaceholder')" />
        </label>
        <label class="mcp-field">
          <span>{{ t('mcp.page.url') }}</span>
          <input v-model="form.url" class="mcp-input" :placeholder="t('mcp.page.urlPlaceholder')" />
        </label>
        <label class="mcp-field">
          <span>{{ t('mcp.page.command') }}</span>
          <input v-model="form.command" class="mcp-input" :placeholder="t('mcp.page.commandPlaceholder')" />
        </label>
        <label class="mcp-field mcp-field--full">
          <span>{{ t('mcp.page.args') }}</span>
          <textarea v-model="form.args" class="mcp-textarea" rows="3" :placeholder="t('mcp.page.argsPlaceholder')"></textarea>
          <span class="mcp-field__hint">{{ t('mcp.page.argsHint') }}</span>
        </label>
        <label class="mcp-field mcp-field--full">
          <span>{{ t('mcp.page.env') }}</span>
          <textarea
            v-model="form.env"
            class="mcp-textarea"
            rows="3"
            :placeholder="editing ? t('mcp.page.envKeepPlaceholder') : t('mcp.page.envPlaceholder')"
          ></textarea>
          <span class="mcp-field__hint">{{ t('mcp.page.envHint') }}</span>
        </label>
        <!-- 官方托管 MCP（POST <站点>/api/mcp/v1，JSON-RPC 2.0）。
             链路：浏览器无法直连（服务端无 CORS），一律经本机网关代理由
             `mcp.servers.probe` 真实握手；Key 由网关写进加密凭证台账。 -->
        <div class="mcp-official mcp-field--full">
          <div class="mcp-official__head">
            <b>{{ t('mcp.official.title') }}</b>
            <button
              type="button"
              class="btn btn--sm btn--ghost"
              data-testid="mcp-official-preset"
              @click="applyOfficialPreset"
            >{{ t('mcp.official.usePreset') }}</button>
          </div>
          <p class="mcp-field__hint">{{ t('mcp.official.hint') }}</p>
          <label class="mcp-field">
            <span>{{ t('mcp.official.keyLabel') }}</span>
            <span class="mcp-official__key">
              <input
                v-model="officialKey"
                class="mcp-input"
                data-testid="mcp-official-key"
                :type="officialKeyVisible ? 'text' : 'password'"
                autocomplete="off"
                :placeholder="t('mcp.official.keyPlaceholder')"
              />
              <button
                type="button"
                class="btn btn--sm btn--ghost"
                data-testid="mcp-official-key-toggle"
                @click="officialKeyVisible = !officialKeyVisible"
              >{{ officialKeyVisible ? t('mcp.official.keyHide') : t('mcp.official.keyShow') }}</button>
            </span>
            <span class="mcp-field__hint">{{ t('mcp.official.keyHint') }}</span>
          </label>
          <div class="mcp-official__actions">
            <button
              type="button"
              class="btn btn--sm btn--primary"
              data-testid="mcp-official-diagnose"
              :disabled="diagnosing"
              :aria-busy="diagnosing ? 'true' : undefined"
              @click="diagnoseOfficial"
            >{{ diagnosing ? t('mcp.official.diagnosing') : t('mcp.official.diagnose') }}</button>
          </div>
          <div
            v-if="officialNotice"
            class="mcp-note"
            :class="{ 'mcp-note--err': !officialNoticeOk }"
            data-testid="mcp-official-notice"
          >{{ officialNotice }}</div>
          <div
            v-if="officialDiag"
            class="mcp-official__result"
            data-testid="mcp-official-result"
            :data-ok="officialDiag.ok ? 'true' : 'false'"
          >
            <div class="mcp-official__status">
              <span class="mcp-badge" :class="officialDiag.ok ? 'mcp-badge--ok' : 'mcp-badge--err'">
                {{ officialDiag.ok ? t('mcp.official.resultOk') : t('mcp.official.resultFailed') }}
              </span>
              <code class="mcp-code">{{ officialDiag.endpoint }}</code>
            </div>
            <p v-if="officialDiag.code" class="mcp-note mcp-note--err" data-testid="mcp-official-code">
              {{ t('mcp.official.errorCode') }} {{ officialDiag.code }}
            </p>
            <p v-if="officialDiag.error" class="mcp-note mcp-note--err" data-testid="mcp-official-error">
              {{ officialDiag.error }}
            </p>
            <p v-if="officialDiag.ok && !officialDiag.callVerified" class="mcp-note" data-testid="mcp-official-unverified">
              {{ t('mcp.official.callUnverified') }}
            </p>
            <p v-if="officialDiag.warning" class="mcp-note mcp-note--err" data-testid="mcp-official-warning">
              {{ officialDiag.warning }}
            </p>
            <template v-if="officialDiag.ok">
              <p class="mcp-note">{{ t('mcp.official.toolsLabel', { n: officialDiag.tools.length }) }}</p>
              <ul v-if="officialDiag.tools.length" class="mcp-tools__list">
                <li v-for="tool in officialDiag.tools" :key="tool.name" class="mcp-tools__row">
                  <code class="mcp-code">{{ tool.name }}</code>
                  <span class="mcp-kind">{{ tool.scope }}</span>
                  <span class="mcp-tools__desc">{{ tool.description || '—' }}</span>
                </li>
              </ul>
              <p v-else class="mcp-note">{{ t('mcp.official.toolsNone') }}</p>
              <p class="mcp-note">{{ t('mcp.official.defaultScopes') }}</p>
            </template>
            <p v-if="officialDiag.note" class="mcp-note">{{ officialDiag.note }}</p>
            <p class="mcp-note">{{ t('mcp.official.disclaimer') }}</p>
          </div>
        </div>
        <div class="mcp-form__actions">
          <button class="btn btn--ghost" @click="formOpen = false">{{ t('mcp.page.cancel') }}</button>
          <button class="btn btn--primary" :disabled="saving" :aria-busy="saving ? 'true' : undefined" @click="saveServer">
            {{ saving ? t('mcp.page.saving') : t('mcp.page.save') }}
          </button>
        </div>
        <div v-if="formResult" class="mcp-form__result" :class="{ 'is-error': !formOk }">{{ formResult }}</div>
      </div>
    </section>

    <!-- ③ 插件声明的 MCP 进程 -->
    <section class="mcp-card">
      <div class="mcp-card__head">
        <div class="mcp-card__title">{{ t('mcp.page.sectionPluginsTitle') }}</div>
        <button class="btn btn--sm btn--ghost" :disabled="pluginBusy" @click="loadPlugins">{{ t('mcp.page.refresh') }}</button>
      </div>
      <div class="mcp-note">{{ t('mcp.page.pluginsHint') }}</div>
      <div v-if="pluginsError" class="mcp-note mcp-note--err">{{ pluginsError }}</div>
      <div v-if="pluginNotice" class="mcp-note" :class="{ 'mcp-note--err': !pluginNoticeOk }">{{ pluginNotice }}</div>
      <table v-if="pluginRows.length" class="mcp-table">
        <thead>
          <tr>
            <th>{{ t('mcp.page.colPlugin') }}</th>
            <th>{{ t('mcp.page.colDeclared') }}</th>
            <th>{{ t('mcp.page.colCommand') }}</th>
            <th>{{ t('mcp.page.colTimeout') }}</th>
            <th>{{ t('mcp.page.colRunning') }}</th>
            <th>{{ t('mcp.page.colTools') }}</th>
            <th>{{ t('mcp.page.colActions') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="p in pluginRows" :key="p.name">
            <td><b>{{ p.name }}</b></td>
            <td>{{ p.declared ? t('mcp.page.declaredYes') : t('mcp.page.declaredNo') }}</td>
            <td>
              <code class="mcp-code">{{ [p.command, ...(p.args || [])].filter(Boolean).join(' ') || '—' }}</code>
            </td>
            <td>{{ typeof p.timeoutMs === 'number' ? `${p.timeoutMs} ms` : '—' }}</td>
            <td>
              <span
                v-if="pluginCallFailure(p.name)"
                class="mcp-badge mcp-badge--warn"
                :title="pluginCallFailure(p.name)!.reason"
              >{{ t('mcp.page.callReadyFailed') }}</span>
              <span v-else class="mcp-badge" :class="p.running ? 'mcp-badge--ok' : ''">
                {{ p.running ? t('mcp.page.running') : t('mcp.page.stopped') }}
              </span>
            </td>
            <td>
              <span v-if="p.error" class="mcp-badge mcp-badge--err" :title="p.error">{{ p.error }}</span>
              <span v-else-if="(p.tools || []).length" class="mcp-env">{{ p.tools.join(', ') }}</span>
              <span v-else class="mcp-dim">{{ t('mcp.page.noTools') }}</span>
            </td>
            <td class="mcp-actions">
              <button v-if="!p.running" class="btn btn--sm btn--primary" :disabled="pluginBusy" :aria-busy="pluginBusy ? 'true' : undefined" @click="startPlugin(p.name)">
                {{ t('mcp.page.start') }}
              </button>
              <button v-else class="btn btn--sm btn--ghost" :disabled="pluginBusy" :aria-busy="pluginBusy ? 'true' : undefined" @click="stopPlugin(p.name)">
                {{ t('mcp.page.stop') }}
              </button>
              <button
                v-if="pluginCallFailure(p.name)"
                class="btn btn--sm btn--ghost"
                :disabled="pluginBusy"
                data-testid="plugin-call-retry"
                @click="retryPluginCall(p.name)"
              >{{ t('mcp.page.retryCall') }}</button>
            </td>
          </tr>
        </tbody>
      </table>
      <div v-else-if="!pluginsError" class="mcp-note">{{ t('mcp.page.noPluginMcp') }}</div>
      <!-- 插件 MCP 工具调用：plugins.mcp.call 此前只有后端与测试。 -->
      <div class="mcp-call">
        <input v-model="pluginCallName" class="mcp-call__input" type="text" placeholder="plugin name" aria-label="plugins.mcp.call name" />
        <input v-model="pluginCallTool" class="mcp-call__input" type="text" placeholder="tool" aria-label="plugins.mcp.call tool" />
        <input v-model="pluginCallArgs" class="mcp-call__input" type="text" placeholder='arguments JSON ({"k":"v"})' aria-label="plugins.mcp.call arguments" />
        <button class="btn btn--sm btn--ghost" :disabled="pluginBusy || !pluginCallName.trim() || !pluginCallTool.trim()" :title="pluginBusy ? t('mcp.page.probing') : ((!pluginCallName.trim() || !pluginCallTool.trim()) ? t('mcp.page.requiredName') : '')" @click="callPluginTool">plugins.mcp.call</button>
      </div>
      <div v-if="pluginCallResult" class="mcp-note">{{ pluginCallResult }}</div>
    </section>

    <!-- ④ 工具清单 -->
    <section class="mcp-card">
      <div class="mcp-card__head">
        <div class="mcp-card__title">{{ t('mcp.page.sectionToolsTitle') }}</div>
        <button class="btn btn--sm btn--ghost" :disabled="toolsBusy || !servers.length || hasPendingDsn" :aria-busy="toolsBusy ? 'true' : undefined" :title="!servers.length ? t('mcp.page.toolsEmpty') : (hasPendingDsn ? t('mcp.page.dsnBulkBlocked') : (toolsBusy ? t('mcp.page.probing') : ''))" @click="probeAll">
          {{ toolsBusy ? t('mcp.page.probing') : t('mcp.page.probeAll') }}
        </button>
      </div>
      <div class="mcp-note">{{ t('mcp.page.toolsHint') }}</div>
      <div v-if="bulkTools?.stale" class="mcp-note">{{ t('mcp.page.toolsStale') }}</div>
      <div v-if="!servers.length" class="mcp-note">{{ t('mcp.page.toolsEmpty') }}</div>
      <div v-for="s in servers" :key="'tools-' + s.name" class="mcp-tools">
        <div class="mcp-tools__head">
          <b>{{ s.name }}</b>
          <template v-if="needsDsn(s)">
            <span class="mcp-badge">{{ t('mcp.page.dsnPending') }}</span>
            <span class="mcp-dim">{{ t('mcp.page.dsnNotProbeable') }}</span>
          </template>
          <template v-else-if="probeState(s.name)">
            <span v-if="probeState(s.name)!.ok && isTrimmed(s.name)" class="mcp-badge mcp-badge--warn">
              {{ t('mcp.page.toolsTrimmed', { shown: TOOL_DISPLAY_BUDGET, total: probeState(s.name)!.tools.length }) }}
            </span>
            <span v-else-if="probeState(s.name)!.ok" class="mcp-badge mcp-badge--ok">
              {{ t('mcp.page.toolsCount', { n: probeState(s.name)!.count ?? probeState(s.name)!.tools.length }) }}
            </span>
            <span v-else class="mcp-badge mcp-badge--err" :title="probeState(s.name)!.error || ''">
              {{ probeState(s.name)!.code || t('mcp.page.probeFailed') }}
            </span>
          </template>
          <span v-else class="mcp-badge">{{ t('mcp.page.toolsNotProbed') }}</span>
        </div>
        <p v-if="probeState(s.name)?.ok && isTrimmed(s.name)" class="mcp-note">
          {{ t('mcp.page.toolsTrimmedHint', { budget: TOOL_DISPLAY_BUDGET, total: probeState(s.name)!.tools.length }) }}
        </p>
        <ul v-if="probeState(s.name)?.ok && visibleToolsForServer(s.name).length" class="mcp-tools__list">
          <li v-for="tool in visibleToolsForServer(s.name)" :key="tool.name" class="mcp-tools__row">
            <code class="mcp-code">{{ tool.name }}</code>
            <span class="mcp-tools__desc">{{ tool.description || '—' }}</span>
          </li>
        </ul>
        <button
          v-if="probeState(s.name)?.ok && isTrimmed(s.name)"
          type="button"
          class="btn btn--sm btn--ghost mcp-tools__more"
          @click="toggleTools(s.name)"
        >
          {{ expandedTools[s.name]
            ? t('mcp.page.toolsCollapse')
            : t('mcp.page.toolsShowAll', { n: probeState(s.name)!.tools.length }) }}
        </button>
        <div v-else-if="probeState(s.name)?.ok" class="mcp-note">{{ t('mcp.page.toolsNone') }}</div>
      </div>
    </section>

    <!-- ⑤ 预置目录：浏览 + 授权请求状态流转（不执行授权）。
         McpCatalog 只发出 `request-authorization` 事件；状态流转由
         `useMcpAuthorization` 接管（见
         docs/design/mcp-authorization-flow-2026-11-29.md §4）：
         请求只记录请求本身（时间 + 范围），不向任何服务发请求；
         没有真实核查调用，就永远不显示“已授权”；滴滴 / 麦当劳可走
         沙箱指引，终点是 sandbox-pending（沙箱，未接真实 OAuth）。
         2026-11-30 新增（mcp-oauth）：sandbox-pending 行有“开始沙箱授权”入口，
         点下后只走到 awaiting-provider 并显示待 Noah 提供沙箱账号的说明，
         不发任何请求（见 docs/design/mcp-oauth-flow-2026-11-30.md §10）。 -->
    <section class="mcp-card">
      <div class="mcp-card__head">
        <div class="mcp-card__title">{{ t('mcp.page.catalogTitle') }}</div>
      </div>
      <div class="mcp-note">{{ t('mcp.page.catalogHint') }}</div>
      <div v-if="catalogNotice" class="mcp-note" data-testid="mcp-catalog-notice">{{ catalogNotice }}</div>
      <div v-if="authRecords.length" class="mcp-auth" data-testid="mcp-auth-states">
        <div
          v-for="record in authRecords"
          :key="record.serviceId"
          class="mcp-auth__row"
          :data-service="record.serviceId"
          :data-status="record.status"
        >
          <div class="mcp-auth__main">
            <strong>{{ record.serviceName }}</strong>
            <span class="mcp-badge">{{ t(`mcp.auth.status.${record.status}`) }}</span>
            <span class="mcp-dim">{{ record.updatedAt }}</span>
          </div>
          <p class="mcp-note">{{ t('mcp.catalog.scopesLabel') }} {{ record.scopes }}</p>
          <p v-if="record.status === 'sandbox-pending'" class="mcp-note" data-testid="mcp-auth-sandbox-note">
            {{ t('mcp.auth.sandboxNote') }}
          </p>
          <!-- 2026-11-30 新增（mcp-oauth）：沙箱授权已开始，待 Noah 提供沙箱账号。
               只做状态流转与说明，不发任何请求、不打开外部页面。 -->
          <p v-if="record.status === 'awaiting-provider' && record.sandbox" class="mcp-note" data-testid="mcp-auth-sandbox-oauth-note">
            {{ t('mcp.auth.sandboxOAuthPending') }}
          </p>
          <div class="mcp-auth__actions">
            <a
              v-if="record.docsUrl && (record.status === 'requested' || record.status === 'awaiting-provider')"
              :href="record.docsUrl"
              target="_blank"
              rel="noopener"
              @click="openProvider(record.serviceId)"
            >{{ t('mcp.auth.openProvider') }}</a>
            <button
              v-if="MCP_SANDBOX_GUIDES[record.serviceId] && record.status === 'requested'"
              type="button"
              class="btn btn--sm btn--ghost"
              @click="openSandbox(record.serviceId)"
            >{{ t('mcp.auth.openSandbox') }}</button>
            <button
              v-if="MCP_SANDBOX_GUIDES[record.serviceId] && record.status === 'sandbox-pending'"
              type="button"
              class="btn btn--sm btn--ghost"
              data-testid="mcp-auth-start-sandbox-oauth"
              @click="startSandboxOAuth(record.serviceId)"
            >{{ t('mcp.auth.startSandboxOAuth') }}</button>
            <button
              v-if="record.status === 'requested' || record.status === 'awaiting-provider' || record.status === 'sandbox-pending'"
              type="button"
              class="btn btn--sm btn--ghost"
              @click="denyAuth(record.serviceId)"
            >{{ t('mcp.auth.deny') }}</button>
            <button
              v-if="record.status === 'requested' || record.status === 'awaiting-provider' || record.status === 'sandbox-pending'"
              type="button"
              class="btn btn--sm btn--ghost"
              @click="revokeAuth(record.serviceId)"
            >{{ t('mcp.auth.revoke') }}</button>
          </div>
        </div>
      </div>
      <McpCatalog @request-authorization="onCatalogAuthorizationRequest" />
    </section>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref, computed, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import EmptyState from '@/components/EmptyState.vue'
import ControlSwitch from '@/components/ControlSwitch.vue'
import McpCatalog from '@/components/marguerite/McpCatalog.vue'
import { DEFAULT_ITEMS } from '@/components/marguerite/mcpCatalogData'
import { MCP_SANDBOX_GUIDES, useMcpAuthorization } from '@/composables/useMcpAuthorization'
import { useRpcStore } from '@/stores/rpc'
import { useConfirm } from '@/composables/useConfirm'
import { usePlatform } from '@/platform'

interface McpServer {
  name: string
  command: string
  args: string[]
  env: string[]
  url?: string | null
  enabled?: boolean
}

/** `mcp.servers.list.catalog` 只用于说明「该服务还需要什么才能探测」。 */
interface McpCatalogEntry {
  id: string
  needsTarget?: string | null
  requires?: { secrets?: string[] }
}

interface ProbeTool {
  name: string
  description?: string
}

interface ProbeState {
  ok: boolean
  tools: ProbeTool[]
  count?: number | null
  error?: string
  code?: string
}

interface ToolsServerState {
  name: string
  ok: boolean
  count?: number | null
  error?: string | null
}

interface ToolsPayload {
  ok: boolean
  tools?: Array<{ name: string; server: string }>
  servers?: ToolsServerState[]
  total?: number
  cached?: boolean
  stale?: boolean
  note?: string
  error?: string
}

interface PluginMcpRow {
  name: string
  declared: boolean
  command?: string
  args?: string[]
  timeoutMs?: number | null
  running: boolean
  tools: string[]
  error?: string | null
}

const { t } = useI18n()
const rpc = useRpcStore()

const servers = ref<McpServer[]>([])
const catalog = ref<McpCatalogEntry[]>([])
const serversError = ref('')
const busy = ref(false)

const probes = ref<Record<string, ProbeState>>({})
const probing = reactive<Record<string, boolean>>({})
/** 工具列表展示预算：超出后只列前 N 个，其余必须显式展开。 */
const TOOL_DISPLAY_BUDGET = 8
const expandedTools = reactive<Record<string, boolean>>({})
const bulkTools = ref<ToolsPayload | null>(null)
const toolsBusy = ref(false)
const toolsError = ref('')

const pluginRows = ref<PluginMcpRow[]>([])
const pluginsError = ref('')
const pluginBusy = ref(false)
const pluginNotice = ref('')
const pluginNoticeOk = ref(true)

const formOpen = ref(false)
const editing = ref('')
const saving = ref(false)
const formResult = ref('')
const formOk = ref(true)
const form = reactive({ name: '', url: '', command: '', args: '', env: '' })
const deleteNotice = ref('')
const deleteOk = ref(true)

const serverSearch = ref('')
type ServerFilterId = 'all' | 'enabled' | 'disabled'
const serverFilter = ref<ServerFilterId>('all')
const serverFilters: Array<{ id: ServerFilterId; labelKey: string }> = [
  { id: 'all', labelKey: 'mcp.page.filterAll' },
  { id: 'enabled', labelKey: 'mcp.page.filterEnabled' },
  { id: 'disabled', labelKey: 'mcp.page.filterDisabled' },
]
const STORAGE_KEY = 'marguerite.mcp.workspace'

try {
  const stored = JSON.parse(sessionStorage.getItem(STORAGE_KEY) || 'null') as {
    formOpen?: unknown
    editing?: unknown
    form?: Partial<typeof form>
    serverSearch?: unknown
    serverFilter?: unknown
  } | null
  if (stored && typeof stored === 'object') {
    if (typeof stored.formOpen === 'boolean') formOpen.value = stored.formOpen
    if (typeof stored.editing === 'string') editing.value = stored.editing
    if (stored.form && typeof stored.form === 'object') {
      for (const key of ['name', 'url', 'command', 'args'] as const) {
        if (typeof stored.form[key] === 'string') form[key] = stored.form[key]
      }
    }
    if (typeof stored.serverSearch === 'string') serverSearch.value = stored.serverSearch
    if (stored.serverFilter === 'all' || stored.serverFilter === 'enabled' || stored.serverFilter === 'disabled') {
      serverFilter.value = stored.serverFilter
    }
  }
} catch { /* 存储不可用时仍可使用当前挂载内的表单。 */ }

watch([formOpen, editing, form, serverSearch, serverFilter], () => {
  try {
    sessionStorage.setItem(STORAGE_KEY, JSON.stringify({
      formOpen: formOpen.value,
      editing: editing.value,
      // env 可能含密钥：只允许留在 KeepAlive 的内存视图里，绝不写浏览器存储。
      form: { name: form.name, url: form.url, command: form.command, args: form.args },
      serverSearch: serverSearch.value,
      serverFilter: serverFilter.value,
    }))
  } catch { /* 隐私模式或额度不足不影响当前编辑。 */ }
}, { deep: true, flush: 'sync' })

const { confirm } = useConfirm()

/* ── 官方托管 MCP：预设 + Bearer Key（仅内存）+ 真实握手诊断 ─────────────
   链路结论（读代码核实，非猜测）：浏览器**不能**直连官方端点 —— `server/app`
   没有任何 CORSMiddleware，而 `Authorization` 头必然触发预检，所以跨源 POST
   会被浏览器拦掉。真实链路是 webui → 本机 Rust 网关（WS RPC）→ `McpClient`
   （HTTP + `Authorization: Bearer`）→ `https://<站点>/api/mcp/v1`。
   因此诊断必须走 `mcp.servers.probe`（它真发 initialize + tools/list），
   Key 必须经 `mcp.servers.add/update` 的 `bearerToken` 交给网关写进加密凭证
   台账 —— 这是网关既有的持久化，不是新设计的方案。 */
const OFFICIAL_SERVER_NAME = 'marguerite-official'

/**
 * 官方契约的 tool → scope 静态映射。网关 probe 只下发 name/description
 * （`core/src/gateway/mcp.rs` 裁掉了 `_meta.required_scope`），所以 scope
 * 只能按契约文档在此声明；未登记的工具如实显示「未知」，不猜。
 */
const OFFICIAL_TOOL_SCOPES: Record<string, string> = {
  'market.daily_bars': 'market.read',
  'market.indicators': 'market.read',
  'market.ping': 'market.read',
  'account.whoami': 'account.read',
  'backtest.sma': 'backtest.run',
  'paper.account.create': 'paper.trade',
  'paper.account.snapshot': 'paper.trade',
  'paper.order.place': 'paper.trade',
  'paper.order.fill': 'paper.trade',
  'paper.order.cancel': 'paper.trade',
}

interface OfficialDiagTool {
  name: string
  description?: string
  scope: string
}

interface OfficialDiag {
  ok: boolean
  endpoint: string
  /** 真实错误码：优先取网关/RPC 错误码，其次取真实错误文本里出现的官方码。 */
  code: string
  error: string
  warning: string
  note: string
  callVerified: boolean
  tools: OfficialDiagTool[]
}

const platform = usePlatform()
const siteBaseUrl = ref('')
/** Key 只驻留内存：绝不进 `form`（`form` 会被 watch 写进 sessionStorage）。 */
const officialKey = ref('')
const officialKeyVisible = ref(false)
const officialNotice = ref('')
const officialNoticeOk = ref(true)
const diagnosing = ref(false)
const officialDiag = ref<OfficialDiag | null>(null)

/** 站点 base 的唯一来源是 license status 的 `siteBaseUrl`；不硬编码任何域名。 */
const officialEndpoint = computed(() => (
  siteBaseUrl.value ? `${siteBaseUrl.value}/api/mcp/v1` : ''
))

async function loadSiteBase() {
  try {
    const status = await platform.license.getStatus()
    siteBaseUrl.value = String(status?.siteBaseUrl || '').replace(/\/+$/, '')
  } catch {
    siteBaseUrl.value = ''
  }
}

function officialScopeFor(tool: string): string {
  return OFFICIAL_TOOL_SCOPES[tool] || t('mcp.official.scopeUnknown')
}

/** 只从**真实**错误文本里提取官方错误码；文本里没有就留空，不编造。 */
function extractOfficialCode(text: string): string {
  const raw = text || ''
  // 契约里 scope 不足的错误码优先：网关可能把它折进错误文本而非独立字段。
  if (raw.includes('INSUFFICIENT_SCOPE')) return 'INSUFFICIENT_SCOPE'
  const match = /\b[A-Z][A-Z0-9_]{3,}\b/.exec(raw)
  return match ? match[0] : ''
}

function applyOfficialPreset() {
  officialDiag.value = null
  if (!officialEndpoint.value) {
    officialNoticeOk.value = false
    officialNotice.value = t('mcp.official.siteBaseMissing')
    return
  }
  if (!editing.value) form.name = OFFICIAL_SERVER_NAME
  form.url = officialEndpoint.value
  form.command = ''
  form.args = ''
  officialNoticeOk.value = true
  officialNotice.value = t('mcp.official.presetApplied', { url: officialEndpoint.value })
}

function resetOfficialState() {
  officialKey.value = ''
  officialKeyVisible.value = false
  officialNotice.value = ''
  officialNoticeOk.value = true
  officialDiag.value = null
}

/**
 * 诊断 = 先把配置（连同 Bearer Key）落到网关，再由网关真实握手。
 * probe 读的是网关已存配置 + 台账里的凭证，不先落配置就没有可握手的对象。
 */
async function diagnoseOfficial() {
  if (diagnosing.value) return
  const name = form.name.trim()
  const url = form.url.trim()
  if (!name || !url) {
    officialNoticeOk.value = false
    officialNotice.value = t('mcp.official.requiredFields')
    officialDiag.value = null
    return
  }
  diagnosing.value = true
  officialNotice.value = ''
  officialDiag.value = null
  try {
    const params: Record<string, unknown> = {
      name,
      url,
      command: form.command.trim(),
      args: parseArgs(form.args),
    }
    const key = officialKey.value.trim()
    if (key) params.bearerToken = key
    const method = editing.value ? 'mcp.servers.update' : 'mcp.servers.add'
    const saved = await rpc.call<{ ok?: boolean; error?: string; code?: string }>(method, params)
    if (saved?.ok === false) {
      const error = saved.error || t('mcp.official.saveFailed')
      officialDiag.value = {
        ok: false,
        endpoint: url,
        code: extractOfficialCode(error) || saved.code || '',
        error,
        warning: '',
        note: '',
        callVerified: false,
        tools: [],
      }
      return
    }
    // Key 已进网关加密台账：立刻清掉内存里的明文，界面不再留副本。
    officialKey.value = ''
    const res = await rpc.call<{
      ok?: boolean
      endpoint?: string
      tools?: ProbeTool[]
      error?: string
      code?: string
      callVerified?: boolean
      lastError?: string | null
      note?: string
    }>('mcp.servers.probe', { name })
    if (res?.ok === false) {
      const error = res.error || t('mcp.page.probeFailed')
      officialDiag.value = {
        ok: false,
        endpoint: url,
        code: extractOfficialCode(error) || res.code || '',
        error,
        warning: '',
        note: '',
        callVerified: false,
        tools: [],
      }
      return
    }
    const lastError = String(res?.lastError || '').trim()
    officialDiag.value = {
      ok: true,
      endpoint: res?.endpoint || url,
      code: lastError ? extractOfficialCode(lastError) : '',
      error: '',
      warning: lastError,
      note: String(res?.note || ''),
      callVerified: Boolean(res?.callVerified),
      tools: (res?.tools || []).map(tool => ({
        name: tool.name,
        description: tool.description,
        scope: officialScopeFor(tool.name),
      })),
    }
  } catch (e) {
    const error = errText(e)
    officialDiag.value = {
      ok: false,
      endpoint: url,
      code: extractOfficialCode(error) || errCode(e) || '',
      error,
      warning: '',
      note: '',
      callVerified: false,
      tools: [],
    }
  } finally {
    diagnosing.value = false
  }
}

const filteredServers = computed(() => {
  const q = serverSearch.value.trim().toLowerCase()
  return servers.value.filter(server => {
    if (serverFilter.value === 'enabled' && server.enabled === false) return false
    if (serverFilter.value === 'disabled' && server.enabled !== false) return false
    if (!q) return true
    return server.name.toLowerCase().includes(q)
      || String(server.url || '').toLowerCase().includes(q)
      || server.command.toLowerCase().includes(q)
      || (server.args || []).some(arg => arg.toLowerCase().includes(q))
  })
})

const enabledCount = computed<number | null>(() => {
  if (!servers.value.length) return null
  return servers.value.filter(server => server.enabled !== false).length
})

const connectedPluginCount = computed(() => pluginRows.value.filter(row => row.running).length)
const hasConnectedPlugin = computed(() => connectedPluginCount.value > 0)

/** 需要 DSN / 目标地址的服务：探测会误导，必须在行内明确「待配置」。 */
function needsDsn(server: McpServer): boolean {
  const entry = catalog.value.find(item => item.id === server.name)
  return Boolean(entry?.needsTarget)
}

const hasPendingDsn = computed(() => servers.value.some(server => needsDsn(server)))

function isTrimmed(name: string): boolean {
  const state = probeState(name)
  return Boolean(state?.ok && state.tools.length > TOOL_DISPLAY_BUDGET)
}

function visibleToolsForServer(name: string): ProbeTool[] {
  const tools = toolsForServer(name)
  return expandedTools[name] ? tools : tools.slice(0, TOOL_DISPLAY_BUDGET)
}

function toggleTools(name: string): void {
  expandedTools[name] = !expandedTools[name]
}

function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

function errCode(e: unknown): string {
  const code = (e as { code?: unknown })?.code
  return typeof code === 'string' ? code : ''
}

async function loadServers() {
  serversError.value = ''
  // 冷加载竞态：视图挂载时 WS 可能仍在 connecting；先等连接就绪再判定能力位，
  // 否则会把「还在握手」误报成「网关不支持 MCP」。
  try {
    await rpc.waitForConnection()
  } catch {
    // 连接失败由后续 call 给出可读错误
  }
  if (!rpc.supportsMethod('mcp.servers.list')) {
    serversError.value = t('mcp.page.unsupported')
    return
  }
  try {
    const res = await rpc.call<{ ok?: boolean; servers?: McpServer[]; catalog?: McpCatalogEntry[]; error?: string }>('mcp.servers.list')
    if (res?.ok === false) {
      serversError.value = res.error || t('mcp.page.loadFailed')
      return
    }
    servers.value = res?.servers || []
    catalog.value = res?.catalog || []
    // 掉线/删除后清掉过期探测结果，避免展示已不存在服务器的状态。
    const names = new Set(servers.value.map((s) => s.name))
    for (const name of Object.keys(probes.value)) {
      if (!names.has(name)) delete probes.value[name]
    }
  } catch (e) {
    serversError.value = t('mcp.page.loadFailedDetail', { error: errText(e) })
  }
}

function openAdd() {
  editing.value = ''
  form.name = ''
  form.url = ''
  form.command = ''
  form.args = ''
  form.env = ''
  formResult.value = ''
  resetOfficialState()
  formOpen.value = true
}

function openEdit(server: McpServer) {
  editing.value = server.name
  form.name = server.name
  form.url = server.url || ''
  form.command = server.command || ''
  form.args = (server.args || []).join('\n')
  // env 值只写不回显：编辑时留空 = 不改；已设置的键在列表的 env 列可见。
  form.env = ''
  formResult.value = ''
  resetOfficialState()
  formOpen.value = true
}

/** 复制一个新条目：名称加 -copy，传输与参数预填，env 留空（避免复制密钥）。 */
function duplicateServer(server: McpServer) {
  editing.value = ''
  form.name = `${server.name}-copy`
  form.url = server.url || ''
  form.command = server.command || ''
  form.args = (server.args || []).join('\n')
  form.env = ''
  formResult.value = ''
  formOk.value = true
  resetOfficialState()
  formOpen.value = true
}

/** 复制服务器配置为 JSON（不含 env 值；只给可分享的结构）。 */
async function copyServer(server: McpServer) {
  const payload = {
    name: server.name,
    url: server.url || '',
    command: server.command,
    args: server.args || [],
    envKeys: server.env || [],
    enabled: server.enabled !== false,
  }
  try {
    await navigator.clipboard.writeText(JSON.stringify(payload, null, 2))
    deleteOk.value = true
    deleteNotice.value = t('mcp.page.copied', { name: server.name })
  } catch {
    deleteOk.value = false
    deleteNotice.value = t('mcp.page.copyFailed')
  }
}

/** 启用/停用：写入 config.yaml，运行期加载会跳过停用项。 */
async function toggleServer(name: string, enabled: boolean) {
  try {
    const res = await rpc.call<{ ok?: boolean; error?: string; code?: string }>(
      'mcp.servers.setEnabled',
      { name, enabled },
    )
    if (res?.ok === false) {
      deleteOk.value = false
      deleteNotice.value = res.error || res.code || t('mcp.page.toggleFailed')
      return
    }
    deleteOk.value = true
    deleteNotice.value = t(enabled ? 'mcp.page.enabledNotice' : 'mcp.page.disabledNotice', { name })
    await loadServers()
  } catch (e) {
    deleteOk.value = false
    deleteNotice.value = t('mcp.page.toggleFailedDetail', { error: errText(e) })
  }
}

function parseArgs(raw: string): string[] {
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean)
}

function parseEnv(raw: string): Record<string, string> {
  const env: Record<string, string> = {}
  for (const line of raw.split(/\r?\n/)) {
    const text = line.trim()
    if (!text) continue
    const idx = text.indexOf('=')
    if (idx <= 0) throw new Error(t('mcp.page.envInvalid', { line: text }))
    env[text.slice(0, idx).trim()] = text.slice(idx + 1).trim()
  }
  return env
}

async function saveServer() {
  if (!form.name.trim()) {
    formOk.value = false
    formResult.value = t('mcp.page.requiredName')
    return
  }
  if (!form.url.trim() && !form.command.trim()) {
    formOk.value = false
    formResult.value = t('mcp.page.requiredTransport')
    return
  }
  let env: Record<string, string> | null = null
  try {
    if (form.env.trim()) env = parseEnv(form.env)
  } catch (e) {
    formOk.value = false
    formResult.value = errText(e)
    return
  }
  saving.value = true
  formResult.value = ''
  try {
    const params: Record<string, unknown> = {
      name: form.name.trim(),
      url: form.url.trim(),
      command: form.command.trim(),
      args: parseArgs(form.args),
    }
    // 编辑时 env 留空 = 保留原值（不回显、不覆盖）；新增时留空 = 空环境。
    if (env) params.env = env
    // Key 只从内存里的输入框取，交给网关写加密台账；绝不进 URL / 日志 / 提示。
    const officialToken = officialKey.value.trim()
    if (officialToken) params.bearerToken = officialToken
    const method = editing.value ? 'mcp.servers.update' : 'mcp.servers.add'
    const res = await rpc.call<{ ok?: boolean; error?: string; code?: string }>(method, params)
    if (res?.ok === false) {
      formOk.value = false
      formResult.value = res.code ? `${res.code}: ${res.error || ''}` : (res.error || t('mcp.page.saveFailed'))
      return
    }
    officialKey.value = ''
    formOk.value = true
    formResult.value = t('mcp.page.saved', { name: form.name.trim() })
    formOpen.value = false
    editing.value = ''
    await loadServers()
  } catch (e) {
    formOk.value = false
    formResult.value = t('mcp.page.saveFailedDetail', { error: errText(e) })
  } finally {
    saving.value = false
  }
}

async function removeServer(name: string) {
  deleteNotice.value = ''
  const approved = await confirm({
    title: t('mcp.page.deleteTitle', { name }),
    body: t('mcp.page.deleteBody', { name }),
    primaryLabel: t('mcp.page.deleteConfirm'),
  })
  if (!approved) return
  try {
    const res = await rpc.call<{ ok?: boolean; error?: string }>('mcp.servers.remove', { name })
    if (res?.ok === false) {
      deleteOk.value = false
      deleteNotice.value = res.error || t('mcp.page.deleteFailed')
      return
    }
    deleteOk.value = true
    deleteNotice.value = t('mcp.page.deleted', { name })
    delete probes.value[name]
    await loadServers()
  } catch (e) {
    deleteOk.value = false
    deleteNotice.value = t('mcp.page.deleteFailedDetail', { error: errText(e) })
  }
}

async function probeOne(name: string) {
  probing[name] = true
  try {
    const res = await rpc.call<{ ok?: boolean; tools?: ProbeTool[]; error?: string; code?: string }>('mcp.servers.probe', { name })
    if (res?.ok === false) {
      probes.value[name] = {
        ok: false,
        tools: [],
        error: res.error || t('mcp.page.probeFailed'),
        code: res.code || undefined,
      }
      return
    }
    probes.value[name] = { ok: true, tools: res?.tools || [] }
  } catch (e) {
    probes.value[name] = {
      ok: false,
      tools: [],
      error: errText(e),
      code: errCode(e) || undefined,
    }
  } finally {
    probing[name] = false
  }
}

async function probeAll() {
  if (toolsBusy.value) return
  toolsBusy.value = true
  toolsError.value = ''
  try {
    await rpc.waitForConnection()
  } catch (error) {
    // 交后续调用报错：这里只记录连接为何没就绪。
    console.warn('[mcp-view] 等待网关连接失败，交给后续 mcp.tools.list 报错', error)
  }
  if (!rpc.supportsMethod('mcp.tools.list')) {
    toolsError.value = t('mcp.page.unsupported')
    toolsBusy.value = false
    return
  }
  try {
    const res = await rpc.call<ToolsPayload>('mcp.tools.list')
    bulkTools.value = res
    if (res?.ok === false) toolsError.value = res.error || t('mcp.page.probeFailed')
  } catch (e) {
    bulkTools.value = null
    toolsError.value = errCode(e) || errText(e)
  } finally {
    toolsBusy.value = false
  }
}

/** 单服务器探测优先，其次 mcp.tools.list 的逐服务器聚合结果。 */
function probeState(name: string): ProbeState | null {
  const single = probes.value[name]
  if (single) return single
  const bulk = bulkTools.value?.servers?.find((s) => s.name === name)
  if (!bulk) return null
  return {
    ok: bulk.ok,
    tools: [],
    count: bulk.count,
    error: bulk.error || undefined,
    code: bulk.ok ? undefined : 'MCP_PROBE_FAILED',
  }
}

function toolsForServer(name: string): ProbeTool[] {
  const single = probes.value[name]
  if (single?.ok) return single.tools
  return (bulkTools.value?.tools || [])
    .filter((tool) => tool.server === name)
    .map((tool) => ({ name: tool.name }))
}

async function loadPlugins() {
  pluginsError.value = ''
  try {
    await rpc.waitForConnection()
  } catch (error) {
    // 同上：连接失败交由 call 报错，这里留下失败原因。
    console.warn('[mcp-view] 等待网关连接失败，交给后续 plugins.mcp.list 报错', error)
  }
  if (!rpc.supportsMethod('plugins.mcp.list')) {
    pluginsError.value = t('mcp.page.unsupported')
    pluginRows.value = []
    return
  }
  pluginBusy.value = true
  try {
    const res = await rpc.call<{ ok?: boolean; plugins?: PluginMcpRow[]; error?: string }>('plugins.mcp.list')
    if (res?.ok === false) {
      pluginsError.value = res.error || t('mcp.page.loadFailed')
      return
    }
    pluginRows.value = res?.plugins || []
  } catch (e) {
    pluginsError.value = t('mcp.page.loadFailedDetail', { error: errText(e) })
  } finally {
    pluginBusy.value = false
  }
}

async function startPlugin(name: string) {
  pluginBusy.value = true
  pluginNotice.value = ''
  try {
    const res = await rpc.call<{ ok?: boolean; tools?: string[]; error?: string; code?: string }>('plugins.mcp.start', { name })
    pluginNoticeOk.value = res?.ok !== false
    pluginNotice.value = pluginNoticeOk.value
      ? t('mcp.page.started', { name, n: (res?.tools || []).length })
      : `${res?.code || ''} ${res?.error || ''}`.trim()
  } catch (e) {
    pluginNoticeOk.value = false
    pluginNotice.value = t('mcp.page.startFailed', { error: errText(e) })
  } finally {
    pluginBusy.value = false
    await loadPlugins()
  }
}

async function stopPlugin(name: string) {
  pluginBusy.value = true
  pluginNotice.value = ''
  try {
    const res = await rpc.call<{ ok?: boolean; error?: string; code?: string }>('plugins.mcp.stop', { name })
    pluginNoticeOk.value = res?.ok !== false
    pluginNotice.value = pluginNoticeOk.value
      ? t('mcp.page.stoppedNotice', { name })
      : `${res?.code || ''} ${res?.error || ''}`.trim()
  } catch (e) {
    pluginNoticeOk.value = false
    pluginNotice.value = t('mcp.page.stopFailed', { error: errText(e) })
  } finally {
    pluginBusy.value = false
    await loadPlugins()
  }
}

/* ── 插件 MCP 工具调用（plugins.mcp.call）────────────────────── */
interface PluginCallFailure {
  name: string
  tool: string
  args: Record<string, unknown>
  reason: string
}

const pluginCallName = ref('')
const pluginCallTool = ref('')
const pluginCallArgs = ref('{}')
const pluginCallResult = ref('')
const pluginCallFailures = ref<Record<string, PluginCallFailure>>({})

function pluginCallFailure(name: string): PluginCallFailure | null {
  return pluginCallFailures.value[name] || null
}

/** 从 `plugins.mcp.call` 回包里提取可读原因：JSON-RPC 错误与 isError 文本都要能说清。 */
function pluginCallReason(res: Record<string, unknown>): string {
  const result = res.result as { isError?: boolean; content?: Array<{ text?: string }> } | undefined
  const texts = (result?.content || [])
    .map(item => String(item?.text || '').trim())
    .filter(Boolean)
  if (texts.length) return texts.join(' ')
  const error = (res.error || (result as { error?: string } | undefined)?.error) as string | undefined
  return error || t('mcp.page.callUnknownError')
}

function recordPluginCall(
  name: string,
  tool: string,
  args: Record<string, unknown>,
  res: Record<string, unknown>,
): boolean {
  const result = res.result as { isError?: boolean } | undefined
  if (res.ok === false || result?.isError === true) {
    const reason = pluginCallReason(res)
    pluginCallFailures.value = {
      ...pluginCallFailures.value,
      [name]: { name, tool, args, reason },
    }
    pluginCallResult.value = t('mcp.page.callFailedResult', { reason })
    return false
  }
  const next = { ...pluginCallFailures.value }
  delete next[name]
  pluginCallFailures.value = next
  pluginCallResult.value = `plugins.mcp.call: ${JSON.stringify(res).slice(0, 300)}`
  return true
}

async function callPluginTool() {
  const name = pluginCallName.value.trim()
  const tool = pluginCallTool.value.trim()
  if (!name || !tool || pluginBusy.value) return
  pluginBusy.value = true
  pluginCallResult.value = ''
  try {
    let args: Record<string, unknown> = {}
    try { args = JSON.parse(pluginCallArgs.value || '{}') as Record<string, unknown> } catch {
      pluginCallResult.value = 'plugins.mcp.call: arguments 不是合法 JSON'
      return
    }
    const res = await rpc.call<Record<string, unknown>>('plugins.mcp.call', { name, tool, arguments: args })
    recordPluginCall(name, tool, args, res)
  } catch (e) {
    pluginCallResult.value = t('mcp.page.callFailedResult', {
      reason: e instanceof Error ? e.message : String(e),
    })
  } finally { pluginBusy.value = false }
}

/** 重试用完全相同的 name / tool / arguments：换参数就是新调用，不是重试。 */
async function retryPluginCall(name: string): Promise<void> {
  const failure = pluginCallFailure(name)
  if (!failure || pluginBusy.value) return
  pluginBusy.value = true
  pluginCallResult.value = ''
  try {
    const res = await rpc.call<Record<string, unknown>>('plugins.mcp.call', {
      name: failure.name,
      tool: failure.tool,
      arguments: failure.args,
    })
    recordPluginCall(failure.name, failure.tool, failure.args, res)
  } catch (e) {
    pluginCallResult.value = t('mcp.page.callFailedResult', {
      reason: e instanceof Error ? e.message : String(e),
    })
  } finally { pluginBusy.value = false }
}

/* ── ⑤ 预置目录：授权请求状态流转（只记录、不执行） ──────────────── */
// McpCatalog 的“请求授权”只发出事件。状态流转由 useMcpAuthorization 接管
// （见 docs/design/mcp-authorization-flow-2026-11-29.md §4）：
// 请求只记录请求本身（时间 + 范围），不向任何服务发送请求；没有真实核查
// 调用，就永远不显示“已授权”；滴滴 / 麦当劳可走沙箱指引，终点是
// sandbox-pending（沙箱，未接真实 OAuth）。
const catalogNotice = ref('')
const mcpAuth = useMcpAuthorization()
const authRecords = computed(() => mcpAuth.records.value)

function onCatalogAuthorizationRequest(id: string): void {
  const item = DEFAULT_ITEMS.find((entry) => entry.id === id)
  if (!item) {
    catalogNotice.value = t('mcp.page.catalogRequestRecorded', { id })
    return
  }
  // The record stores what the user saw: resolve the item copy through
  // the current locale (mcpCatalogData carries key references only).
  mcpAuth.requestAuthorization({
    id: item.id,
    name: t(item.nameKey),
    scopes: t(item.scopesKey),
    status: item.status,
    docsUrl: item.docsUrl,
  })
  catalogNotice.value = t('mcp.page.catalogRequestRecorded', { id })
}

function openProvider(serviceId: string): void {
  mcpAuth.markAwaitingProvider(serviceId)
}

function openSandbox(serviceId: string): void {
  mcpAuth.markSandboxPending(serviceId)
}

/**
 * 2026-11-30 新增（mcp-oauth）：sandbox-pending 行的“开始沙箱授权”入口。
 * 只做状态流转（sandbox-pending → awaiting-provider）并显示待提供沙箱账号的说明；
 * 不发任何请求、不打开外部页面、不触碰凭证。
 */
function startSandboxOAuth(serviceId: string): void {
  mcpAuth.markSandboxOAuthStarted(serviceId)
}

function denyAuth(serviceId: string): void {
  mcpAuth.deny(serviceId)
}

function revokeAuth(serviceId: string): void {
  mcpAuth.revoke(serviceId)
}

async function loadAll() {
  busy.value = true
  try {
    await Promise.all([loadServers(), loadPlugins(), loadSiteBase()])
  } finally {
    busy.value = false
  }
}

onMounted(() => {
  void loadAll()
})
</script>

<style scoped>
.mcp-stage { padding: 24px 28px; max-width: 1200px; margin: 0 auto; }
.mcp-error {
  margin-top: var(--sp-4);
  padding: var(--sp-3) var(--sp-4);
  border-radius: var(--radius-sm);
  border: 1px solid color-mix(in srgb, var(--danger) 30%, transparent);
  background: color-mix(in srgb, var(--danger) 10%, var(--card));
  color: var(--danger);
  font-size: var(--fs-xs);
}
.mcp-card {
  margin-top: var(--sp-4);
  padding: var(--sp-4);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
  background: var(--card);
}
.mcp-card__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
  flex-wrap: wrap;
}
.mcp-card__title { font-size: var(--fs-sm); font-weight: 700; color: var(--text); }
.mcp-note { margin-top: var(--sp-2); font-size: var(--fs-xs); color: var(--text-dim); word-break: break-word; }
.mcp-note--err { color: var(--danger); }
.mcp-auth { margin-top: var(--sp-3); display: grid; gap: var(--sp-3); }
.mcp-auth__row { padding: var(--sp-3) var(--sp-3); border: 1px solid var(--hairline); border-radius: var(--radius-sm); background: var(--bg-hover); }
.mcp-auth__main { display: flex; align-items: center; gap: var(--sp-2); flex-wrap: wrap; font-size: var(--fs-xs); }
.mcp-auth__actions { display: flex; align-items: center; gap: var(--sp-3); flex-wrap: wrap; margin-top: var(--sp-2); font-size: var(--fs-xs); }
.mcp-table { width: 100%; border-collapse: collapse; margin-top: var(--sp-3); font-size: var(--fs-xs); }
.mcp-table th,
.mcp-table td {
  text-align: left;
  padding: 7px 8px;
  border-bottom: 1px solid var(--hairline);
  vertical-align: top;
}
.mcp-table th { color: var(--text-dim); font-weight: 600; }
.mcp-code { font-family: var(--font-mono, monospace); font-size: var(--fs-2xs); color: var(--text); word-break: break-all; }
.mcp-env { font-family: var(--font-mono, monospace); font-size: var(--fs-2xs); color: var(--text-muted); word-break: break-all; }
.mcp-dim { color: var(--text-dim); }
.mcp-kind {
  display: inline-block;
  margin-right: var(--sp-2);
  padding: 1px 7px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}
.mcp-badge {
  display: inline-block;
  padding: 1px 8px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--hairline);
  background: var(--bg-hover);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  white-space: nowrap;
}
.mcp-badge--ok {
  border-color: color-mix(in srgb, var(--ok) 45%, transparent);
  background: color-mix(in srgb, var(--ok) 12%, var(--card));
  color: var(--ok);
}
.mcp-badge--err {
  border-color: color-mix(in srgb, var(--danger) 45%, transparent);
  background: color-mix(in srgb, var(--danger) 12%, var(--card));
  color: var(--danger);
}
.mcp-badge--warn {
  border-color: color-mix(in srgb, var(--warn) 45%, transparent);
  background: color-mix(in srgb, var(--warn) 12%, var(--card));
  color: var(--warn);
}
.mcp-summary {
  margin-top: var(--sp-3);
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.mcp-dsn-note { display: block; margin-top: 2px; }
.mcp-tools__more { margin-top: var(--sp-2); }
.mcp-call { display: flex; flex-wrap: wrap; align-items: center; gap: var(--sp-2); margin-top: var(--sp-2); }
.mcp-call__input { flex: 1 1 180px; min-height: 34px; padding: 0 var(--sp-2); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); background: var(--bg-elevated); color: var(--text); }
.mcp-actions { display: flex; gap: var(--sp-2); flex-wrap: wrap; }
.mcp-danger { color: var(--danger); }
.mcp-form { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--sp-3); margin-top: var(--sp-3); }
.mcp-field { display: flex; flex-direction: column; gap: var(--sp-1); font-size: var(--fs-2xs); color: var(--text-dim); }
.mcp-field--full { grid-column: 1 / -1; }
.mcp-field__hint { color: var(--text-dim); font-size: var(--fs-2xs); line-height: 1.5; }
.mcp-input,
.mcp-textarea {
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg);
  color: var(--text);
  font-size: var(--fs-xs);
  outline: none;
}
.mcp-input:focus,
.mcp-textarea:focus { border-color: var(--accent); }
.mcp-input:disabled { opacity: 0.6; }
.mcp-textarea { resize: vertical; font-family: var(--font-mono, monospace); }
.mcp-form__actions {
  grid-column: 1 / -1;
  display: flex;
  justify-content: flex-end;
  gap: var(--sp-2);
  margin-top: var(--sp-1);
}
.mcp-form__result {
  grid-column: 1 / -1;
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--radius-sm);
  font-size: var(--fs-xs);
  background: color-mix(in srgb, var(--ok) 10%, var(--card));
  color: var(--ok);
}
.mcp-form__result.is-error {
  background: color-mix(in srgb, var(--danger) 10%, var(--card));
  color: var(--danger);
}
.mcp-official {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
}
.mcp-official__head { display: flex; align-items: center; justify-content: space-between; gap: var(--sp-2); flex-wrap: wrap; font-size: var(--fs-xs); }
.mcp-official__key { display: flex; align-items: center; gap: var(--sp-2); }
.mcp-official__key .mcp-input { flex: 1 1 auto; min-width: 0; }
.mcp-official__actions { display: flex; justify-content: flex-end; gap: var(--sp-2); }
.mcp-official__result {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--card);
}
.mcp-official__status { display: flex; align-items: center; gap: var(--sp-2); flex-wrap: wrap; }
.mcp-tools { margin-top: var(--sp-3); padding-top: var(--sp-3); border-top: 1px solid var(--hairline); }
.mcp-tools__head { display: flex; align-items: center; gap: var(--sp-2); flex-wrap: wrap; font-size: var(--fs-xs); }
.mcp-tools__list { list-style: none; margin: var(--sp-2) 0 0; padding: 0; display: flex; flex-direction: column; gap: var(--sp-1); }
.mcp-tools__row { display: flex; gap: var(--sp-3); align-items: baseline; font-size: var(--fs-xs); }
.mcp-tools__desc { color: var(--text-muted); font-size: var(--fs-2xs); word-break: break-word; }
@media (max-width: 767.98px) {
  .mcp-form { grid-template-columns: minmax(0, 1fr); }
  .mcp-stage { padding: var(--sp-4) var(--sp-4); }
}
.mcp-toolbar { align-items: center; display: flex; flex-wrap: wrap; gap: var(--sp-3); margin-top: var(--sp-4); }
.mcp-search { align-items: center; background: var(--bg); border: 1px solid var(--hairline); border-radius: var(--radius-md); display: flex; gap: var(--sp-2); min-width: 260px; padding: 7px 11px; }
.mcp-search input { background: transparent; border: 0; color: var(--text); font-family: inherit; font-size: var(--fs-xs); outline: none; width: 100%; }
.mcp-chips { display: flex; flex-wrap: wrap; gap: var(--sp-2); }
.mcp-chip { background: var(--bg); border: 1px solid var(--hairline); border-radius: var(--radius-pill); color: var(--text-dim); cursor: pointer; font: inherit; font-size: var(--fs-xs); padding: var(--sp-1) var(--sp-3); }
.mcp-chip:hover { color: var(--text); }
.mcp-chip.is-active { background: color-mix(in srgb, var(--accent) 12%, var(--card)); border-color: var(--accent); color: var(--accent); }
.mcp-count { color: var(--text-dim); font-size: var(--fs-2xs); }
@media (max-width: 767.98px) {
  .mcp-search { flex: 1 1 100%; }
}
</style>
