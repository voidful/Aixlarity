import { withGuidepup } from '@guidepup/playwright';
import { devices } from '@playwright/test';

export default withGuidepup({
	testMatch: '*.spec.mjs',
	timeout: 4 * 60 * 1000,
	// VoiceOver itself does not always start at once on a busy machine.
	retries: 2,
	reporter: 'list',
	projects: [{ name: 'webkit', use: { ...devices['Desktop Safari'], viewport: null, deviceScaleFactor: undefined } }],
});
