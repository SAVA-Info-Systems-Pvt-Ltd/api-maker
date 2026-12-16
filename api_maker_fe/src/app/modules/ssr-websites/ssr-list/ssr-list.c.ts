import { Component, OnInit } from '@angular/core';
import { Router } from '@angular/router';
import { ConfirmationService } from 'primeng/api';
import { GeneralCS } from '../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { ISsrWebsite, ISsrWebsiteDetails } from '../services/ssr.i';
import { SsrS } from '../services/ssr.s';

declare let moment: any;

/**
 * The websites of the account : open one, see it, copy it, turn it off, remove it, or make a new one from a template.
 */
@Component({
    selector: 'app-ssr-list',
    templateUrl: './ssr-list.c.html',
    styleUrls: ['../ssr-websites.scss', './ssr-list.c.scss'],
})
export class SsrListC implements OnInit {
    websites: ISsrWebsite[] = [];
    loading = true;
    filter = '';
    showNew = false;
    /** The website whose copy is being named. */
    copying: ISsrWebsite | null = null;
    copyName = '';
    busy = false;

    constructor(
        private ssrS: SsrS,
        private router: Router,
        private notificationCS: NotificationCS,
        private confirmationService: ConfirmationService,
        private generalS: GeneralCS,
    ) {
    }

    async ngOnInit() {
        this.generalS.setNewTitle('SSR Websites');
        await this.load();
    }

    async load() {
        this.loading = true;
        try {
            this.websites = await this.ssrS.list();
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.loading = false;
        }
    }

    get shown(): ISsrWebsite[] {
        const words = this.filter.trim().toLowerCase();
        if (!words) return this.websites;
        return this.websites.filter((website) => `${website.name} ${website.title} ${website.description ?? ''}`.toLowerCase().includes(words));
    }

    open(website: ISsrWebsite) {
        this.router.navigate(['/ssr-websites/website', website._id]).then();
    }

    address(website: ISsrWebsite): string {
        return this.ssrS.publicUrl(website.name);
    }

    /** `/ssr/<apiPath>` : the websites of the account answer below it. */
    get base(): string {
        return this.ssrS.basePath('').replace(/\/$/, '');
    }

    when(date?: string): string {
        return date ? moment(date).fromNow() : '';
    }

    async visit(website: ISsrWebsite, event: Event) {
        event.stopPropagation();
        try {
            const preview = await this.ssrS.previewUrl(website._id, '/');
            window.open(preview.url, '_blank', 'noopener');
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        }
    }

    async toggle(website: ISsrWebsite, event?: Event) {
        event?.stopPropagation();
        try {
            const updated = await this.ssrS.update(website._id, { active: !website.active });
            Object.assign(website, updated);
            this.notificationCS.showSuccess(website.active ? `${website.name} answers again.` : `${website.name} answers no more (404).`);
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        }
    }

    startCopy(website: ISsrWebsite, event: Event) {
        event.stopPropagation();
        this.copying = website;
        this.copyName = `${website.name}-copy`;
    }

    async copy() {
        if (!this.copying) return;
        this.busy = true;
        try {
            await this.ssrS.duplicate(this.copying._id, this.copyName.trim().toLowerCase());
            this.notificationCS.showSuccess(`${this.copyName} is a copy of ${this.copying.name}.`);
            this.copying = null;
            await this.load();
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.busy = false;
        }
    }

    remove(website: ISsrWebsite, event: Event) {
        event.stopPropagation();
        this.confirmationService.confirm({
            header: `Remove ${website.name} ?`,
            message: `The website and its ${website.files ?? ''} files are removed : ${this.ssrS.basePath(website.name)} answers 404. What a commit of git has stays in the repository.`,
            icon: 'fas fa-trash text-danger',
            acceptLabel: 'Remove',
            rejectLabel: 'Keep',
            accept: async () => {
                try {
                    await this.ssrS.remove(website._id);
                    this.notificationCS.showSuccess(`${website.name} is removed.`);
                    await this.load();
                } catch (error) {
                    this.notificationCS.showErrorMessageFromErrorObject(error);
                }
            },
        });
    }

    created(website: ISsrWebsiteDetails) {
        this.showNew = false;
        this.router.navigate(['/ssr-websites/website', website._id]).then();
    }
}
