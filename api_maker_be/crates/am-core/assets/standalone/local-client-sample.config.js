module.exports = () => {
    return {
        webSocketURL: '', // URL of your backend
        syncToken: '', // Go to user profile and generate sync token
        adminUserPath: 'admin',
        name: '', // Optional : the name other developers & the admin panel see for this local client (else user@machine). AM_LOCAL_CLIENT_NAME wins over it
    };
};
