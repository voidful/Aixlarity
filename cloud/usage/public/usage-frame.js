// Runs on its own origin. The Google tag cannot read the guide, its form
// inputs, the address bar or the site's storage. Never initialize on direct visits.
(function () {
    'use strict';
    const site = 'https://aixlarity.com';
    if (parent === window || window.origin !== 'https://usage.aixlarity.com') return;
    addEventListener('message', event => {
        if (event.source !== parent || event.origin !== site || event.ports.length !== 1) return;
        const { id, client, page, lang } = event.data ?? {};
        const port = event.ports[0];
        if (![id, client, page].every(field => typeof field === 'string')
            || !/^G-[A-Z0-9]{8,15}$/.test(id) || !/^[a-f0-9]{32}$/.test(client)
            || !/^[a-z-]{1,24}$/.test(page) || !['en', 'zh_tw'].includes(lang)) return;

        // Only this tab knows the random input. Use the numeric format GA
        // expects, keeping the upper half of the first number for desktop.
        const left = (Number.parseInt(client.slice(0, 8), 16) >>> 1) || 1;
        const right = Number.parseInt(client.slice(18, 26), 16) || 1;
        const tabId = left + '.' + right;
        const path = (lang === 'en' ? '/en/' : '/') + (page === 'home' ? '' : page + '/');
        window.dataLayer = [];
        function tag() { window.dataLayer.push(arguments); }
        tag('consent', 'default', {
            analytics_storage: 'granted', ad_storage: 'denied', ad_user_data: 'denied',
            ad_personalization: 'denied', personalization_storage: 'denied',
        });
        tag('set', 'ads_data_redaction', true);
        const options = {
            send_page_view: false, client_id: tabId,
            page_location: site + path, page_referrer: '', page_title: 'Aixlarity / ' + page,
            allow_google_signals: false, allow_ad_personalization_signals: false,
            cookie_domain: location.hostname, cookie_expires: 0, cookie_update: false,
            cookie_flags: 'SameSite=Strict;Secure',
        };
        // A provisioned stream can auto-configure on "js", before "config".
        // Set the same restrictions first so even that initial page view
        // stays off, and the tab code and cookie scope never use defaults.
        tag('set', options);
        tag('js', new Date());
        tag('config', id, options);
        const script = document.createElement('script');
        script.src = 'https://www.googletagmanager.com/gtag/js?id=' + id;
        script.referrerPolicy = 'no-referrer';
        script.onload = () => {
            port.onmessage = ({ data }) => {
                if (data === null) {
                    window['ga-disable-' + id] = true;
                    for (const key of ['_ga', '_ga_' + id.slice(2)]) {
                        document.cookie = key + '=; Max-Age=0; Domain=' + location.hostname + '; Path=/; Secure; SameSite=Strict';
                    }
                    port.postMessage('stopped');
                    port.close();
                    return;
                }
                tag('event', data.name, { ...data.params, send_to: id });
            };
            // A blocker can replace the tag with an empty script and still
            // fire "load". Ask the runtime to confirm the tab code locally
            // before enabling the questionnaire. Return only the outcome.
            tag('get', id, 'client_id', value => {
                port.postMessage(value === tabId ? 'ready' : 'unavailable');
            });
        };
        script.onerror = () => port.postMessage('unavailable');
        document.head.appendChild(script);
    }, { once: true });
})();
