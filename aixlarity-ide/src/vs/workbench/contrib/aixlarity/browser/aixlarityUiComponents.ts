import { append, $ } from '../../../../base/browser/dom.js';
import type { AgentArtifactKind, AgentArtifactState, AgentArtifactStatus, AgentTaskStatus } from './aixlarityArtifactModel.js';
import type { AiDiffImpactMap } from './aixlarityDiffModel.js';

export function providerActiveLabel(provider: any, activeWorkspaceProviderId: string, activeGlobalProviderId: string, currentProviderId: string): string {
    const id = String(provider?.id || '');
    if (!id) {
        return 'not active';
    }
    if (id === activeWorkspaceProviderId) {
        return 'workspace active';
    }
    if (id === activeGlobalProviderId) {
        return 'user active';
    }
    if (id === currentProviderId) {
        return 'current';
    }
    return 'ready';
}

export function taskStatusMeta(status: AgentTaskStatus): { label: string; background: string; foreground: string } {
    switch (status) {
        case 'queued': return { label: 'Queued', background: 'color-mix(in srgb, var(--vscode-descriptionForeground) 18%, transparent)', foreground: 'var(--vscode-descriptionForeground)' };
        case 'running': return { label: 'Running', background: 'color-mix(in srgb, var(--vscode-textLink-foreground, #4daafc) 18%, transparent)', foreground: 'var(--vscode-textLink-foreground, #4daafc)' };
        case 'waiting_review': return { label: 'Review', background: 'color-mix(in srgb, var(--vscode-editorWarning-foreground, #fbbf24) 18%, transparent)', foreground: 'var(--vscode-editorWarning-foreground, #fbbf24)' };
        case 'paused': return { label: 'Paused', background: 'color-mix(in srgb, var(--vscode-editorWarning-foreground, #fbbf24) 18%, transparent)', foreground: 'var(--vscode-editorWarning-foreground, #fbbf24)' };
        case 'completed': return { label: 'Done', background: 'color-mix(in srgb, var(--vscode-testing-iconPassed, #4ade80) 18%, transparent)', foreground: 'var(--vscode-testing-iconPassed, #4ade80)' };
        case 'failed': return { label: 'Failed', background: 'color-mix(in srgb, var(--vscode-errorForeground, #f87171) 18%, transparent)', foreground: 'var(--vscode-errorForeground, #f87171)' };
        case 'stopped': return { label: 'Stopped', background: 'color-mix(in srgb, var(--vscode-descriptionForeground) 16%, transparent)', foreground: 'var(--vscode-descriptionForeground)' };
    }
}

export function artifactStatusStyle(status: AgentArtifactStatus): string {
    switch (status) {
        case 'approved': return 'background: color-mix(in srgb, var(--vscode-testing-iconPassed, #4ade80) 18%, transparent); color: var(--vscode-testing-iconPassed, #4ade80);';
        case 'rejected': return 'background: color-mix(in srgb, var(--vscode-errorForeground, #f87171) 18%, transparent); color: var(--vscode-errorForeground, #f87171);';
        case 'needs_review': return 'background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #fbbf24) 18%, transparent); color: var(--vscode-editorWarning-foreground, #fbbf24);';
        case 'draft':
        default: return 'background: color-mix(in srgb, var(--vscode-descriptionForeground) 16%, transparent); color: var(--vscode-descriptionForeground);';
    }
}

export function artifactIconClass(kind: AgentArtifactKind): string {
    switch (kind) {
        case 'implementation_plan':
        case 'task_list': return 'codicon-checklist';
        case 'walkthrough': return 'codicon-book';
        case 'code_diff': return 'codicon-diff';
        case 'screenshot':
        case 'browser_recording': return 'codicon-browser';
        case 'terminal_transcript': return 'codicon-terminal';
        case 'test_report': return 'codicon-beaker';
        case 'file_change': return 'codicon-file-code';
        case 'checkpoint': return 'codicon-save';
        case 'approval_decision': return 'codicon-shield';
        case 'context_bundle': return 'codicon-target';
        case 'contrast_review': return 'codicon-compare-changes';
        case 'human_harness_audit': return 'codicon-law';
        default: return 'codicon-file';
    }
}

export function artifactKindLabel(kind: AgentArtifactKind): string {
    if (kind === 'human_harness_audit') {
        return 'Safety Audit';
    }
    if (kind === 'approval_decision') {
        return 'Permission';
    }
    if (kind === 'context_bundle') {
        return 'Context';
    }
    if (kind === 'contrast_review') {
        return 'Review Comparison';
    }
    return kind.split('_').map(part => part.charAt(0).toUpperCase() + part.slice(1)).join(' ');
}

export function artifactDisplayName(artifact: AgentArtifactState): string {
    if (artifact.kind === 'human_harness_audit' && artifact.name === 'Human Harness Audit') {
        return 'Safety Audit';
    }
    return artifact.name;
}

export function renderArtifactChip(container: HTMLElement, artifact: AgentArtifactState, onOpen: (artifactId: string) => void): HTMLElement {
    const chip = append(container, $('span.aixlarity-artifact-chip', {
        title: `${artifactKindLabel(artifact.kind)} - ${artifact.status}`
    }));
    append(chip, $(`span.codicon.${artifactIconClass(artifact.kind)}`, { style: 'font-size: 11px;' }));
    const name = append(chip, $('span.artifact-name'));
    name.textContent = artifactDisplayName(artifact);
    const badge = append(chip, $('span', {
        style: `font-size: 9px; padding: 1px 4px; border-radius: 2px; ${artifactStatusStyle(artifact.status)}`
    }));
    badge.textContent = artifact.status.replace('_', ' ');
    chip.addEventListener('click', () => onOpen(artifact.id));
    return chip;
}

export function renderDiffImpactMap(container: HTMLElement, impactMap: AiDiffImpactMap): HTMLElement {
    const map = append(container, $('div.aixlarity-diff-impact-map'));
    const groups: Array<[string, string[]]> = [
        ['Impact Map', impactMap.symbols],
        ['Test Hints', impactMap.testCommands],
        ['Risk Paths', impactMap.riskFiles],
        ['Review Cues', impactMap.reviewCues],
    ];
    for (const [title, items] of groups) {
        const group = append(map, $('div.aixlarity-diff-impact-group'));
        append(group, $('div.aixlarity-diff-impact-title')).textContent = title;
        for (const item of items.slice(0, 4)) {
            append(group, $('span.aixlarity-diff-impact-item', { title: item })).textContent = item;
        }
    }
    return map;
}
