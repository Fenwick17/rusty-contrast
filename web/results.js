// Result rendering helpers: status badges, per-area numbers and warnings.

const STATUS_ICON = {
  pass: '✓',
  fail: '✕',
  unverified: '?',
  none: '—',
};

const STATUS_TEXT = {
  pass: 'PASS',
  fail: 'FAIL',
  unverified: 'UNVERIFIED',
  none: 'NOT RUN',
};

const KNOWN_STATUSES = new Set(['pass', 'fail', 'unverified']);

function badgeStatus(status) {
  return KNOWN_STATUSES.has(status) ? status : 'none';
}

/** Build a status badge with an icon and text, so colour is never the only cue. */
export function createBadge(status) {
  const kind = badgeStatus(status);
  const badge = document.createElement('span');
  badge.className = `badge ${kind}`;

  const icon = document.createElement('span');
  icon.className = 'badge-icon';
  icon.setAttribute('aria-hidden', 'true');
  icon.textContent = STATUS_ICON[kind];

  const label = document.createElement('span');
  label.textContent = STATUS_TEXT[kind];

  badge.append(icon, label);
  return badge;
}

/** Warnings that belong to the area at a zero-based index. */
export function areaWarnings(report, index) {
  if (!report || !Array.isArray(report.warnings)) {
    return [];
  }
  const prefix = `area ${index + 1}:`;
  return report.warnings.filter((warning) => warning.startsWith(prefix));
}

function setBadge(badge, status) {
  const kind = badgeStatus(status);
  badge.className = `badge ${kind}`;
  badge.replaceChildren();
  const icon = document.createElement('span');
  icon.className = 'badge-icon';
  icon.setAttribute('aria-hidden', 'true');
  icon.textContent = STATUS_ICON[kind];
  const label = document.createElement('span');
  label.textContent = STATUS_TEXT[kind];
  badge.append(icon, label);
}

function definition(label, value) {
  const term = document.createElement('dt');
  term.textContent = label;
  const description = document.createElement('dd');
  description.textContent = value;
  return [term, description];
}

function warningList(warnings) {
  const list = document.createElement('ul');
  list.className = 'area-warnings';
  for (const warning of warnings) {
    const item = document.createElement('li');
    item.textContent = warning;
    list.append(item);
  }
  return list;
}

/**
 * Render the overall status badge, summary and warnings.
 */
export function renderOverall(elements, { report, areaCount, stale }) {
  const { badge, summary, warnings } = elements;
  if (report) {
    setBadge(badge, report.status);
    const counts = { pass: 0, fail: 0, unverified: 0 };
    for (const area of report.areas) {
      counts[area.status] += 1;
    }
    summary.textContent =
      `${report.areas.length} area${report.areas.length === 1 ? '' : 's'}: ` +
      `${counts.pass} pass, ${counts.fail} fail, ${counts.unverified} unverified.` +
      (stale ? ' Showing the last valid result.' : '');
  } else {
    setBadge(badge, 'none');
    summary.textContent =
      areaCount === 0 ? 'No areas yet.' : 'Waiting for a valid result.';
  }

  if (warnings) {
    warnings.replaceChildren(
      ...(report?.warnings ?? []).map((warning) => {
        const item = document.createElement('li');
        item.textContent = warning;
        return item;
      }),
    );
  }
}

/** Render one area's status badge, numbers, reliability and warnings. */
export function renderAreaResult(container, { report, index }) {
  container.replaceChildren();
  const area = report?.areas?.[index];
  if (!area) {
    const empty = document.createElement('p');
    empty.className = 'area-empty';
    empty.textContent = 'No result yet.';
    container.append(createBadge('none'), empty);
    return;
  }

  const header = document.createElement('p');
  header.className = 'area-result-header';
  header.append(createBadge(area.status));

  const list = document.createElement('dl');
  list.className = 'area-stats';
  list.append(
    ...definition('Median ratio', `${area.median_ratio.toFixed(2)}:1`),
    ...definition('Worst ratio', `${area.worst_ratio.toFixed(2)}:1`),
    ...definition('Failing', `${area.failing_pct.toFixed(2)}%`),
    ...definition('Text share', `${(area.text_share * 100).toFixed(2)}%`),
    ...definition('Reliability', area.reliability),
  );

  container.append(header, list);

  const warnings = areaWarnings(report, index);
  if (warnings.length > 0) {
    container.append(warningList(warnings));
  }
}

/** Put the full report JSON into the collapsed details block. */
export function renderReportJson(element, report) {
  element.textContent = report ? JSON.stringify(report, null, 2) : '';
}