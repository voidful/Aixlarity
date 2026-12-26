import { Registry } from '../../../../platform/registry/common/platform.js';
import { Extensions as ViewExtensions, IViewContainersRegistry, IViewsRegistry, ViewContainerLocation, IViewDescriptor } from '../../../../workbench/common/views.js';
import { SyncDescriptor } from '../../../../platform/instantiation/common/descriptors.js';
import { ViewPaneContainer } from '../../../../workbench/browser/parts/views/viewPaneContainer.js';
import { Codicon } from '../../../../base/common/codicons.js';
import { registerIcon } from '../../../../platform/theme/common/iconRegistry.js';
import { ILocalizedString, localize, localize2 } from '../../../../nls.js';
import { aixChinese, aixLabel } from '../common/aixlarityStrings.js';
import { AixlarityAgentViewPane } from './aixlarityView.js';
import { Action2, registerAction2, MenuId } from '../../../../platform/actions/common/actions.js';
import { IViewsService } from '../../../services/views/common/viewsService.js';
import { ServicesAccessor } from '../../../../platform/instantiation/common/instantiation.js';
import { ISCMService } from '../../scm/common/scm.js';
import { IMarkerService } from '../../../../platform/markers/common/markers.js';
import { KeyCode, KeyMod } from '../../../../base/common/keyCodes.js';
import { KeybindingWeight } from '../../../../platform/keybinding/common/keybindingsRegistry.js';
import { ContextKeyExpr } from '../../../../platform/contextkey/common/contextkey.js';

// Keep the original title too, so English command-palette queries still work.
function commandTitle(title: ILocalizedString): ILocalizedString {
	return aixChinese ? { original: title.original, value: aixLabel(title.original) } : title;
}

export const VIEWLET_ID = 'workbench.view.aixlarity.v2';
export const VIEW_ID = 'workbench.view.aixlarity.agent.v2';

const aixlarityViewIcon = registerIcon('aixlarity-view-icon', Codicon.robot, aixLabel(localize('aixlarityViewIcon', 'Icon for the Aixlarity Agent sidebar.')));

// Register Aixlarity View Container (Sidebar Icon)
const viewContainer = Registry.as<IViewContainersRegistry>(ViewExtensions.ViewContainersRegistry).registerViewContainer({
	id: VIEWLET_ID,
	title: commandTitle(localize2('aixlarityAgent', 'Aixlarity Agent')),
	ctorDescriptor: new SyncDescriptor(ViewPaneContainer, [VIEWLET_ID, { mergeViewWithContainerWhenSingleView: true }]),
	hideIfEmpty: false,
	icon: aixlarityViewIcon,
	order: 1,
}, ViewContainerLocation.AuxiliaryBar);

// Register the actual View Pane (Inside the Sidebar Container)
const viewDescriptor: IViewDescriptor = {
	id: VIEW_ID,
	name: commandTitle(localize2('aixlarityChat', 'Aixlarity Agent Chat')),
	containerIcon: aixlarityViewIcon,
	ctorDescriptor: new SyncDescriptor(AixlarityAgentViewPane),
	canToggleVisibility: false,
	canMoveView: true,
	collapsed: false
};

Registry.as<IViewsRegistry>(ViewExtensions.ViewsRegistry).registerViews([viewDescriptor], viewContainer);

async function openAixlarityAgentView(accessor: ServicesAccessor): Promise<AixlarityAgentViewPane | undefined> {
	const viewsService = accessor.get(IViewsService);
	return (await viewsService.openView<AixlarityAgentViewPane>(VIEW_ID, true)) || undefined;
}

type AixlarityProviderSetupIntent = 'choose-provider' | 'add-api-key' | 'select-model';

async function openAixlarityProviderSetup(accessor: ServicesAccessor, intent: AixlarityProviderSetupIntent): Promise<void> {
	const view = await openAixlarityAgentView(accessor);
	view?.openProviderSetup(intent);
}

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'aixlarity.openAgentChat',
			title: commandTitle(localize2('aixlarityOpenAgentChat', 'Aixlarity: Open Agent Chat')),
			category: localize2('aixlarityCategory', 'Aixlarity'),
			f1: true,
			icon: aixlarityViewIcon,
			// Cmd/Ctrl+L follows the Cursor convention so newcomers land in
			// chat with the shortcut they already know. It intentionally
			// shadows "Expand Line Selection" (rebindable) but stays out of
			// the terminal, where Ctrl+L means clear.
			keybinding: {
				weight: KeybindingWeight.WorkbenchContrib,
				primary: KeyMod.CtrlCmd | KeyCode.KeyL,
				when: ContextKeyExpr.not('terminalFocus'),
			},
		});
	}

	async run(accessor: ServicesAccessor): Promise<void> {
		const view = await openAixlarityAgentView(accessor);
		view?.focusChatInput();
	}
});

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'aixlarity.chooseProvider',
			title: commandTitle(localize2('aixlarityChooseProvider', 'Aixlarity: Choose Provider')),
			category: localize2('aixlarityCategory', 'Aixlarity'),
			f1: true,
			icon: Codicon.server,
		});
	}

	async run(accessor: ServicesAccessor): Promise<void> {
		await openAixlarityProviderSetup(accessor, 'choose-provider');
	}
});

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'aixlarity.addApiKey',
			title: commandTitle(localize2('aixlarityAddApiKey', 'Aixlarity: Add API Key')),
			category: localize2('aixlarityCategory', 'Aixlarity'),
			f1: true,
			icon: Codicon.key,
		});
	}

	async run(accessor: ServicesAccessor): Promise<void> {
		await openAixlarityProviderSetup(accessor, 'add-api-key');
	}
});

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'aixlarity.selectModel',
			title: commandTitle(localize2('aixlaritySelectModel', 'Aixlarity: Select Model')),
			category: localize2('aixlarityCategory', 'Aixlarity'),
			f1: true,
			icon: Codicon.vm,
		});
	}

	async run(accessor: ServicesAccessor): Promise<void> {
		await openAixlarityProviderSetup(accessor, 'select-model');
	}
});

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'aixlarity.generateCommitMessage',
			title: commandTitle(localize2('aixlarityGenerateCommitMessage', 'Generate with Aixlarity')),
			icon: aixlarityViewIcon,
			menu: {
				id: MenuId.SCMInputBox,
				group: 'navigation',
				order: 1
			}
		});
	}

	async run(accessor: ServicesAccessor): Promise<void> {
		const scmService = accessor.get(ISCMService);
		const view = await openAixlarityAgentView(accessor);
		if (view) {
			view.generateCommitMessage(scmService);
		}
	}
});

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'aixlarity.explainSelection',
			title: commandTitle(localize2('aixlarityExplainSelection', 'Aixlarity: Explain Selection')),
			category: localize2('aixlarityCategory', 'Aixlarity'),
			f1: true,
			icon: aixlarityViewIcon,
			menu: [
				{ id: MenuId.EditorContext, group: 'aixlarity', order: 1 },
				{ id: MenuId.MarkerHoverStatusBar, group: 'aixlarity', order: 1 }
			]
		});
	}

	async run(accessor: ServicesAccessor): Promise<void> {
		const view = await openAixlarityAgentView(accessor);
		view?.explainSelection();
	}
});

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'aixlarity.fixSelection',
			title: commandTitle(localize2('aixlarityFixSelection', 'Aixlarity: Fix Selection')),
			category: localize2('aixlarityCategory', 'Aixlarity'),
			f1: true,
			icon: aixlarityViewIcon,
			menu: [
				{ id: MenuId.EditorContext, group: 'aixlarity', order: 2 },
				{ id: MenuId.MarkerHoverStatusBar, group: 'aixlarity', order: 2 }
			]
		});
	}

	async run(accessor: ServicesAccessor): Promise<void> {
		const view = await openAixlarityAgentView(accessor);
		view?.fixSelection();
	}
});

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'aixlarity.draftInlineEdit',
			title: commandTitle(localize2('aixlarityDraftInlineEdit', 'Aixlarity: Draft Inline Edit')),
			category: localize2('aixlarityCategory', 'Aixlarity'),
			f1: true,
			icon: aixlarityViewIcon,
			menu: [
				{ id: MenuId.EditorContext, group: 'aixlarity', order: 3 }
			]
		});
	}

	async run(accessor: ServicesAccessor): Promise<void> {
		const view = await openAixlarityAgentView(accessor);
		view?.draftInlineEdit();
	}
});

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'aixlarity.reviewCurrentFile',
			title: commandTitle(localize2('aixlarityReviewCurrentFile', 'Aixlarity: Review Current File')),
			category: localize2('aixlarityCategory', 'Aixlarity'),
			f1: true,
			icon: aixlarityViewIcon,
			menu: [
				{ id: MenuId.EditorTitle, group: 'navigation', order: 20 },
				{ id: MenuId.EditorContext, group: 'aixlarity', order: 4 }
			]
		});
	}

	async run(accessor: ServicesAccessor): Promise<void> {
		const view = await openAixlarityAgentView(accessor);
		view?.reviewCurrentFile();
	}
});

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'aixlarity.sendProblemsToAgent',
			title: commandTitle(localize2('aixlaritySendProblems', 'Aixlarity: Send Problems to Agent')),
			category: localize2('aixlarityCategory', 'Aixlarity'),
			f1: true,
			icon: aixlarityViewIcon,
			menu: {
				id: MenuId.ProblemsPanelContext,
				group: 'navigation',
				order: 0
			}
		});
	}

	async run(accessor: ServicesAccessor): Promise<void> {
		const markerService = accessor.get(IMarkerService);
		const view = await openAixlarityAgentView(accessor);
		view?.sendProblemsToAgent(markerService);
	}
});
