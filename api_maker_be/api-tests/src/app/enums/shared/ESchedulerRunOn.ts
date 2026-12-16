/** Where a scheduler runs (`runOn` of a scheduler) : on one server when it says nothing. */
export enum ESchedulerRunOn {
    /** Each run happens once, on one server of the installation : the servers share the schedulers. */
    ONE_SERVER = 'ONE_SERVER',
    /** Each run happens on every server, once on each. */
    EVERY_SERVER = 'EVERY_SERVER',
    /** Each run happens on every server, once in each runner of the sandbox of its language. */
    EVERY_RUNNER = 'EVERY_RUNNER',
}
