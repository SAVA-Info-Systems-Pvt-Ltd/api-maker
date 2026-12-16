import S from '../../Settings';

class SProcessUtils {
    public isLoaded: boolean = true;

    constructor() {
        // it will stop crashing app when promise is rejected and unhandled.
        process.on('unhandledRejection', (error: Error, promise) => {
            // console.log('Oh Lord! We forgot to handle a promise rejection here: ', promise);
            // console.log('The error was: ', error);
            S.logger.error(error);
        });
        process.on('uncaughtException', function(error, origin) {
            S.logger.error(error);
        });
        // Once the terminal this process writes to has closed (or the reader of its stdout pipe is gone), every write
        // fails with EIO / EPIPE, and Node emits that as an 'error' event on process.stdout / stderr, even for console.log.
        // Without a listener it is an uncaught exception : the handler above logs it, that log fails the same way, and
        // each log line becomes an endless chain that keeps the process at 100% CPU, too busy to answer any request.
        // Nothing can be printed there any more, so these errors are dropped.
        process.stdout.on('error', () => {});
        process.stderr.on('error', () => {});
    }
}

const temp = new SProcessUtils();
export default temp;
