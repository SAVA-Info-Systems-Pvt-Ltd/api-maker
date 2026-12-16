import { Component, EventEmitter, OnInit, Output } from '@angular/core';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { ISsrWebsiteDetails, ISsrWebsiteTemplate } from '../services/ssr.i';
import { SsrS } from '../services/ssr.s';

/** The icon of each category of template. */
const ICONS: Record<string, string> = {
    Start: 'fa-rocket',
    Content: 'fa-newspaper',
    Commerce: 'fa-shopping-bag',
    App: 'fa-chart-line',
    Marketing: 'fa-bullhorn',
};

/**
 * A new website : a template to start from (each with what it shows and what it needs), its name (its address) and its
 * title.
 */
@Component({
    selector: 'app-ssr-new-website',
    templateUrl: './ssr-new-website.c.html',
    styleUrls: ['../ssr-websites.scss', './ssr-new-website.c.scss'],
})
export class SsrNewWebsiteC implements OnInit {
    @Output() closed = new EventEmitter<void>();
    @Output() created = new EventEmitter<ISsrWebsiteDetails>();

    templates: ISsrWebsiteTemplate[] = [];
    chosen: ISsrWebsiteTemplate | null = null;
    name = '';
    title = '';
    description = '';
    /** The name was typed : the title no longer writes it. */
    nameTouched = false;
    busy = false;
    loading = true;

    constructor(private ssrS: SsrS, private notificationCS: NotificationCS) {
    }

    async ngOnInit() {
        try {
            this.templates = (await this.ssrS.templates()).websites;
            this.choose(this.templates[0]);
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.loading = false;
        }
    }

    iconOf(template: ISsrWebsiteTemplate): string {
        return ICONS[template.category] || 'fa-globe';
    }

    choose(template?: ISsrWebsiteTemplate) {
        if (!template) return;
        this.chosen = template;
        if (!this.title || this.templates.some((other) => other.title === this.title)) this.title = template.id === 'blank' ? '' : template.title.split(' : ')[0];
        if (!this.nameTouched) this.name = this.nameOf(this.title || template.id);
    }

    titleChanged() {
        if (!this.nameTouched) this.name = this.nameOf(this.title);
    }

    nameChanged() {
        this.nameTouched = true;
        this.name = this.name.toLowerCase();
    }

    /** A title as a name : small letters, digits, `-`. */
    nameOf(text: string): string {
        return (text || '')
            .toLowerCase()
            .normalize('NFKD')
            .replace(/[\u0300-\u036f]/g, '')
            .replace(/[^a-z0-9_-]+/g, '-')
            .replace(/^[-_]+|[-_]+$/g, '')
            .slice(0, 64);
    }

    /** `/ssr/<apiPath>` : the websites of the account answer below it. */
    get base(): string {
        return this.ssrS.basePath('').replace(/\/$/, '');
    }

    get nameProblem(): string {
        if (!this.name) return `The name is the address of the website : ${this.base}/<name>.`;
        if (!/^[a-z0-9][a-z0-9_-]{0,63}$/.test(this.name)) return 'Small letters, digits, - and _, starting with a letter or a digit, 64 at most.';
        return '';
    }

    async create() {
        if (!this.chosen || this.nameProblem) return;
        this.busy = true;
        try {
            const website = await this.ssrS.create({
                name: this.name,
                title: this.title.trim() || this.name,
                description: this.description.trim(),
                template: this.chosen.id,
            });
            this.notificationCS.showSuccess(`${website.name} is made from the template ${this.chosen.title}.`);
            this.created.emit(website);
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.busy = false;
        }
    }
}
