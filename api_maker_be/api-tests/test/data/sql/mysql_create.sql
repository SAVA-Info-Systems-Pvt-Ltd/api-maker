SET NAMES utf8mb4;
SET FOREIGN_KEY_CHECKS = 0;

DROP DATABASE IF EXISTS `inventory`;
CREATE DATABASE `inventory` CHARACTER SET 'utf8' COLLATE 'utf8_general_ci';
USE `inventory`;


DROP TABLE IF EXISTS `customers`;
CREATE TABLE `customers`
(
    `customer_id` int UNSIGNED                      NOT NULL AUTO_INCREMENT,
    `first_name`  varchar(45) CHARACTER SET utf8mb4 NOT NULL,
    `last_name`   varchar(45) CHARACTER SET utf8mb4 NOT NULL,
    `phone`       bigint                            NOT NULL,
    `last_update` timestamp(0)                      NOT NULL DEFAULT CURRENT_TIMESTAMP(0) ON UPDATE CURRENT_TIMESTAMP(0),
    `pincode` int(255) NOT NULL,
    `shipping_id` int(11) DEFAULT NULL,
    PRIMARY KEY (`customer_id`) USING BTREE,
    INDEX `idx_actor_last_name` (`last_name`) USING BTREE
) ENGINE = InnoDB
  AUTO_INCREMENT = 201
  CHARACTER SET = utf8mb4
  ROW_FORMAT = DYNAMIC;
ALTER TABLE customers AUTO_INCREMENT = 1;

INSERT INTO `customers` (`first_name`, `last_name`, `phone`, `last_update`, `pincode`, `shipping_id`) VALUES ('PENELOPE', 'GUINESS', 123456789,'2006-02-15 04:34:33', 100050, 1);
INSERT INTO `customers` (`first_name`, `last_name`, `phone`, `last_update`, `pincode`, `shipping_id`) VALUES ('NICK', 'WAHLBERG', 1123456789,'2006-02-15 04:34:33', 111111, 2);
INSERT INTO `customers` (`first_name`, `last_name`, `phone`, `last_update`, `pincode`, `shipping_id`) VALUES ('ED', 'CHASE', 2123456789,'2006-02-15 04:34:33', 222222, 3);
INSERT INTO `customers` (`first_name`, `last_name`, `phone`, `last_update`, `pincode`, `shipping_id`) VALUES ('JENNIFER', 'DAVIS', 3123456789,'2006-02-15 04:34:33', 100050, 4);
INSERT INTO `customers` (`first_name`, `last_name`, `phone`, `last_update`, `pincode`, `shipping_id`) VALUES ('JOHNNY', 'LOLLOBRIGIDA', 4123456789,'2006-02-15 04:34:33', 485125, 1);
INSERT INTO `customers` (`first_name`, `last_name`, `phone`, `last_update`, `pincode`, `shipping_id`) VALUES ('JOHNNY', 'LOLLOBRIGIDA', 5123456789,'2006-02-15 04:34:33', 123456, 2);
INSERT INTO `customers` (`first_name`, `last_name`, `phone`, `last_update`, `pincode`, `shipping_id`) VALUES ('GRACE', 'MOSTEL', 6123456789,'2006-02-15 04:34:33', 356589, 3);
INSERT INTO `customers` (`first_name`, `last_name`, `phone`, `last_update`, `pincode`, `shipping_id`) VALUES ('MATTHEW', 'JOHANSSON', 7123456789,'2006-02-15 04:34:33', 100050, 4);
INSERT INTO `customers` (`first_name`, `last_name`, `phone`, `last_update`, `pincode`, `shipping_id`) VALUES ('JOE', 'SWANK', 8123456789,'2006-02-15 04:34:33', 251415, 1);
INSERT INTO `customers` (`first_name`, `last_name`, `phone`, `last_update`, `pincode`, `shipping_id`) VALUES ('CHRISTIAN', 'GABLE', 9123456789,'2006-02-15 04:34:33', 100050, null);


DROP TABLE IF EXISTS `customers_strs`;
CREATE TABLE `customers_strs`
(
    `customer_id` varchar(32) NOT NULL,
    `first_name`  varchar(255) DEFAULT NULL,
    `last_name`   varchar(255) DEFAULT NULL,
    PRIMARY KEY (`customer_id`)
) ENGINE = InnoDB
  DEFAULT CHARSET = utf8;

INSERT INTO `customers_strs`(`customer_id`, `first_name`, `last_name`) VALUES ('1', 'Tom', 'Cruise');
INSERT INTO `customers_strs`(`customer_id`, `first_name`, `last_name`) VALUES ('2', 'James', 'Bond');


DROP TABLE IF EXISTS `customers_two_primary_key`;
CREATE TABLE `customers_two_primary_key`
(
    `customer_id` smallint UNSIGNED                 NOT NULL AUTO_INCREMENT,
    `user_id`     smallint UNSIGNED                 NOT NULL,
    `first_name`  varchar(45) CHARACTER SET utf8mb4 NOT NULL,
    `last_name`   varchar(45) CHARACTER SET utf8mb4 NOT NULL,
    `phone`       bigint                            NOT NULL,
    `last_update` timestamp(0)                      NOT NULL DEFAULT CURRENT_TIMESTAMP(0) ON UPDATE CURRENT_TIMESTAMP(0),
    PRIMARY KEY (`customer_id`, `user_id`) USING BTREE,
    INDEX `idx_actor_last_name` (`last_name`) USING BTREE
) ENGINE = InnoDB
  AUTO_INCREMENT = 201
  CHARACTER SET = utf8mb4
  ROW_FORMAT = DYNAMIC;
ALTER TABLE customers_two_primary_key AUTO_INCREMENT = 1;

INSERT INTO `customers_two_primary_key` (`user_id`, `first_name`, `last_name`, `phone`, `last_update`) VALUES (3, 'PENELOPE', 'GUINESS', 123456789,'2006-02-15 04:34:33');
INSERT INTO `customers_two_primary_key` (`user_id`, `first_name`, `last_name`, `phone`, `last_update`) VALUES (4, 'NICK', 'WAHLBERG', 1123456789,'2006-02-15 04:34:33');
INSERT INTO `customers_two_primary_key` (`user_id`, `first_name`, `last_name`, `phone`, `last_update`) VALUES (4, 'NICK 2', 'WAHLBERG 2', 1123456789,'2006-02-15 04:34:33');


DROP TABLE IF EXISTS `products`;
CREATE TABLE `products`
(
    `id`          int(11) NOT NULL AUTO_INCREMENT,
    `name`        varchar(255)     NOT NULL,
    `description` varchar(255)              DEFAULT NULL,
    `image_url`   varchar(1000)             DEFAULT NULL,
    `price`       double(16, 2)    NOT NULL,
    `category_id` int(11)          NOT NULL,
    `owner_id`    int(11)          NOT NULL,
    `created_at`  datetime                  DEFAULT NULL,
    `status`      tinyint(4)       NOT NULL DEFAULT '1',
    PRIMARY KEY (`id`)
) ENGINE = InnoDB
  AUTO_INCREMENT = 16
  DEFAULT CHARSET = utf8mb4
  ROW_FORMAT = DYNAMIC;
ALTER TABLE products AUTO_INCREMENT = 1;

INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Mariam66', 'sdf', 'http://lorempixel.com/640/480/food', 42187.00, 56572, 1, '2021-02-04 02:37:00', 0);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Mariam33', 'rtrtghrt', 'http://lorempixel.com/640/480/food', 42187.00, 56572, 2, '2021-02-04 02:37:00', 0);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Mariam23', 'iowe', 'http://lorempixel.com/640/480/food', 42187.00, 56572, 3, '2021-02-04 02:37:00', 0);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Breanne', 'Legacy', 'http://placeimg.com/640/480/cats', 16047.00, 61764, 4, '2021-02-07 21:10:00', 0);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Norberto', 'Product', 'http://placeimg.com/640/480/people', 21410.00, 30384, 5, '2021-02-08 03:14:00', 0);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Jameson', 'Chief', 'http://placeimg.com/640/480/city', 20283.00, 48949, 6, '2021-02-08 01:06:00', 0);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Ramiro', 'Internal', 'http://placeimg.com/640/480/people', 30929.00, 33305, 7, '2021-02-08 02:55:00', 0);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Candelario', 'Dynamic', 'http://placeimg.com/640/480/nightlife', 44216.00, 54108, 8, '2021-02-08 11:59:00', 1);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Katelyn', 'Internal', 'http://placeimg.com/640/480/fashion', 60502.00, 44954, 9, '2021-02-08 14:10:00', 1);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Katlyn', 'Future', 'http://placeimg.com/640/480/animals', 55112.00, 89355, 1, '2021-02-08 11:13:00', 0);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Blanca', 'Forward', 'http://placeimg.com/640/480/nightlife', 76424.00, 43394, 2, '2021-02-08 00:17:00', 0);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Nicklaus', 'Central', 'http://placeimg.com/640/480/cats', 46690.00, 40600, 3, '2021-02-08 02:02:00', 1);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Bernadine', 'Central', 'http://placeimg.com/640/480/city', 60269.00, 95045, 3, '2021-02-07 14:58:01', 1);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Era', 'Chief', 'http://placeimg.com/640/480/cats', 83578.00, 74408, 4, '2021-02-08 20:23:00', 1);
INSERT INTO `products` (`name`, `description`, `image_url`, `price`, `category_id`, `owner_id`, `created_at`, `status`) VALUES ('Era', 'abc', 'http://placeimg.com/640/480/cats', 83578.00, 74408, 20, '2021-02-08 20:23:00', 1);



DROP TABLE IF EXISTS `customer_profile_image_maps`;
CREATE TABLE `customer_profile_image_maps`
(
    `customer_id` int(11)      DEFAULT NULL,
    `image_url`   varchar(255) DEFAULT NULL
) ENGINE = InnoDB
  DEFAULT CHARSET = utf8mb4
  ROW_FORMAT = DYNAMIC;

INSERT INTO `customer_profile_image_maps` VALUES (1, 'https://picsum.photos/200/300');
INSERT INTO `customer_profile_image_maps` VALUES (2, 'https://picsum.photos/200/300');
INSERT INTO `customer_profile_image_maps` VALUES (3, 'https://picsum.photos/200/300');
INSERT INTO `customer_profile_image_maps` VALUES (4, 'https://picsum.photos/200/300');


DROP TABLE IF EXISTS `orders`;
CREATE TABLE `orders`  (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `customer_id` int(11) NULL DEFAULT NULL,
  `total` bigint(255) NULL DEFAULT NULL,
  `product_id` int(11) NOT NULL,
  `pincode` int(255) NULL DEFAULT NULL,
  `shipping_id` int(11) NULL DEFAULT NULL,
  PRIMARY KEY (`id`) USING BTREE,
  KEY `order_to_products` (`product_id`),
  CONSTRAINT `order_to_products` FOREIGN KEY (`product_id`) REFERENCES `products` (`id`) ON DELETE CASCADE ON UPDATE CASCADE
) ENGINE = InnoDB AUTO_INCREMENT = 5 CHARACTER SET = utf8 COLLATE = utf8_general_ci ROW_FORMAT = Dynamic;

INSERT INTO `orders` (`id`, `customer_id`, `total`, `product_id`, `pincode`, `shipping_id`) VALUES (1, 1, 42187, 1, 111111, 1);
INSERT INTO `orders` (`id`, `customer_id`, `total`, `product_id`, `pincode`, `shipping_id`) VALUES (2, 2, 42187, 2, 222222, 2);
INSERT INTO `orders` (`id`, `customer_id`, `total`, `product_id`, `pincode`, `shipping_id`) VALUES (3, 4, 16047, 4, 100050, 3);
INSERT INTO `orders` (`id`, `customer_id`, `total`, `product_id`, `pincode`, `shipping_id`) VALUES (4, 8, 14526, 6, 485125, 4);


DROP TABLE IF EXISTS `cities`;
CREATE TABLE `cities` (
   `id` int(11) NOT NULL AUTO_INCREMENT,
   `state_id` int(255) NULL DEFAULT NULL,
   `city_name` varchar(45) DEFAULT NULL,
   PRIMARY KEY (`id`) USING BTREE
) ENGINE = InnoDB
  AUTO_INCREMENT = 101
  CHARACTER SET = utf8mb4
  ROW_FORMAT = DYNAMIC
  COLLATE = utf8mb4_general_ci;
ALTER TABLE cities AUTO_INCREMENT = 1;

INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (101, 201, 'AHMEDABAD');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (102, 201, 'RAJKOT');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (103, 201, 'SURAT');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (104, 201, 'VADODARA');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (105, 202, 'KOCHI');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (106, 202, 'KANNUR');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (107, 202, 'PONNANI');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (108, 203, 'AMRITSAR');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (109, 203, 'MOHALI');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (110, 204, 'DUNCAN');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (111, 204, 'BENSON');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (112, 204, 'AVONDALE');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (113, 204, 'ELOY');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (114, 205, 'LAKEVILLE');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (115, 205, 'BROOKLYN PARK');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (116, 205, 'WOODBURY');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (117, 206, 'RALEIGH');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (118, 206, 'CHARLOTTE');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (119, 207, 'NAGOYA');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (120, 208, 'TSU');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (121, 209, 'SENDAI');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (122, 210, 'MAEBASHI');
INSERT INTO `cities` (`id`, `state_id`, `city_name`) VALUES (123, 210, 'KANRA');


DROP TABLE IF EXISTS `states`;
CREATE TABLE `states` (
   `id` int(11) NOT NULL AUTO_INCREMENT,
   `country_id` int(255) NULL DEFAULT NULL,
   `state_name` varchar(45) DEFAULT NULL,
   PRIMARY KEY (`id`) USING BTREE
) ENGINE = InnoDB
  AUTO_INCREMENT = 201
  CHARACTER SET = utf8mb4
  ROW_FORMAT = DYNAMIC
  COLLATE = utf8mb4_general_ci;
ALTER TABLE states AUTO_INCREMENT = 1;

INSERT INTO `states` (`id`, `country_id`, `state_name`) VALUES (201, 301, 'GUJARAT');
INSERT INTO `states` (`id`, `country_id`, `state_name`) VALUES (202, 301, 'KERALA');
INSERT INTO `states` (`id`, `country_id`, `state_name`) VALUES (203, 301, 'PUNJAB');
INSERT INTO `states` (`id`, `country_id`, `state_name`) VALUES (204, 302, 'ARIZONA');
INSERT INTO `states` (`id`, `country_id`, `state_name`) VALUES (205, 302, 'MINNESOTA');
INSERT INTO `states` (`id`, `country_id`, `state_name`) VALUES (206, 302, 'NORTH CAROLINA');
INSERT INTO `states` (`id`, `country_id`, `state_name`) VALUES (207, 303, 'AICHI');
INSERT INTO `states` (`id`, `country_id`, `state_name`) VALUES (208, 303, 'MIE');
INSERT INTO `states` (`id`, `country_id`, `state_name`) VALUES (209, 303, 'MIYAGI');
INSERT INTO `states` (`id`, `country_id`, `state_name`) VALUES (210, 303, 'GUNMA');



DROP TABLE IF EXISTS `countries`;
CREATE TABLE `countries` (
   `id` int(11) NOT NULL AUTO_INCREMENT,
   `country_name` varchar(45) DEFAULT NULL,
   PRIMARY KEY (`id`) USING BTREE
) ENGINE = InnoDB
  AUTO_INCREMENT = 301
  CHARACTER SET = utf8mb4
  ROW_FORMAT = DYNAMIC
  COLLATE = utf8mb4_general_ci;
ALTER TABLE countries AUTO_INCREMENT = 1;

INSERT INTO `countries` (`id`, `country_name`) VALUES (301, 'INDIA');
INSERT INTO `countries` (`id`, `country_name`) VALUES (302, 'USA');
INSERT INTO `countries` (`id`, `country_name`) VALUES (303, 'JAPAN');


DROP TABLE IF EXISTS `customer_products`;
CREATE TABLE `customer_products`  (
   `customer` varchar(255) NULL,
   `product` varchar(255) NULL
) ENGINE = InnoDB CHARACTER SET = utf8mb4 COLLATE = utf8mb4_general_ci;

ALTER TABLE customer_products;

INSERT INTO `customer_products` (`customer`, `product`) VALUES ('JENNIFER', 'Nicklaus');
INSERT INTO `customer_products` (`customer`, `product`) VALUES ('GRACE', 'Katelyn');
INSERT INTO `customer_products` (`customer`, `product`) VALUES ('CHRISTIAN', 'Norberto');
INSERT INTO `customer_products` (`customer`, `product`) VALUES ('CHRISTIAN', 'Katelyn');

DROP TABLE IF EXISTS `users`;
CREATE TABLE `users`  (
   `user_name` varchar(255) NULL,
   `password` varchar(255) NULL
) ENGINE = InnoDB CHARACTER SET = utf8mb4 COLLATE = utf8mb4_general_ci;

ALTER TABLE users;

INSERT INTO `users` (`user_name`, `password`) VALUES ('JENNIFER', 'U2FsdGVkX19YRAI00JaRWRuQ6tTAcvzUCrwbsl+uJ54='); -- password = Vincent
INSERT INTO `users` (`user_name`, `password`) VALUES ('GRACE', 'U2FsdGVkX1+uCe6IWzsdJBdHLtH/MwP3x44feYtGBWU='); -- password = Kadiya
INSERT INTO `users` (`user_name`, `password`) VALUES ('CHRISTIAN', 'U2FsdGVkX1/yooa8igQtTj1LM5V5naV8r57ka66kS3k='); -- password = Patel
INSERT INTO `users` (`user_name`, `password`) VALUES ('CHRISTIAN', 'U2FsdGVkX189UVe2J0db0P1XAcWT1PNVFIc5U+AWB3s='); -- password = Goswami


DROP TABLE IF EXISTS `managers`;
CREATE TABLE `managers`  (
                        `id` int(11) NOT NULL,
                        `salary` int(11) DEFAULT NULL,
                        `manager_id` int(11) DEFAULT NULL,
                        `name` varchar(255)  DEFAULT NULL,
                        `groups` varchar(255)  DEFAULT NULL
) ENGINE = InnoDB CHARACTER SET = utf8mb4 COLLATE = utf8mb4_general_ci;

ALTER TABLE managers;

INSERT INTO `managers` (`id`, `salary`, `manager_id`, `name`, `groups`) VALUES (1, 101, 1, 'JENNIFER', 'FullPermissionGroup');
INSERT INTO `managers` (`id`, `salary`, `manager_id`, `name`, `groups`) VALUES (2, 102, 4, 'GRACE', 'FullPermissionGroup');
INSERT INTO `managers` (`id`, `salary`, `manager_id`, `name`, `groups`) VALUES (3, 103, 2, 'CHRISTIAN', 'FullPermissionGroup');
INSERT INTO `managers` (`id`, `salary`, `manager_id`, `name`, `groups`) VALUES (4, 104, 3, 'CHIS', 'notPermission');


DROP TABLE IF EXISTS `all_types`;
CREATE TABLE `all_types`  (
        `t_bigint` bigint NOT NULL,
		`t_binary` BINARY NOT NULL,
		`t_bit` BIT(8) NOT NULL,
        `t_blob` BLOB NOT NULL,
        `t_char` CHAR NOT NULL,
        `t_date` DATE NOT NULL,
        `t_datetime` DATETIME NOT NULL,
        `t_decimal` DECIMAL NOT NULL,
		`t_double` DOUBLE NOT NULL,
        `t_enum` ENUM('red') NOT NULL,
        `t_float` FLOAT NOT NULL,
        `t_int` INT NOT NULL,
        `t_integer` INTEGER NOT NULL,
        `t_json` JSON NOT NULL,
        `t_longblob` LONGBLOB NOT NULL,
        `t_longtest` LONGTEXT NOT NULL,
        `t_mediumblob` MEDIUMBLOB NOT NULL,
        `t_mediumint` MEDIUMINT NOT NULL,
        `t_mediumtext` MEDIUMTEXT NOT NULL,
        `t_numeric` NUMERIC NOT NULL,
        `t_real` REAL NOT NULL,
        `t_set` SET('qq') NOT NULL,
        `t_smallint` SMALLINT NOT NULL,
        `t_text` TEXT NOT NULL,
        `t_time` TIME NOT NULL,
        `t_timestamp` TIMESTAMP NOT NULL,
        `t_tinyblob` TINYBLOB NOT NULL,
        `t_tinyint` TINYINT NOT NULL,
        `t_tinytext` TINYTEXT NOT NULL,
        `t_varbinary` VARBINARY(10) NOT NULL,
        `t_varchar` VARCHAR(255) NOT NULL
) ENGINE = InnoDB CHARACTER SET = utf8mb4 COLLATE = utf8mb4_general_ci;

ALTER TABLE all_types;
INSERT INTO `all_types` (`t_bigint`,`t_binary`,`t_bit`,`t_blob`,`t_char`,`t_date`,`t_datetime`,`t_decimal`,`t_double`,`t_enum`,`t_float`,`t_int`,`t_integer`,`t_json`,`t_longblob`,`t_longtest`,`t_mediumblob`,`t_mediumint`,`t_mediumtext`,`t_numeric`,`t_real`,`t_set`,`t_smallint`,`t_text`,`t_time`,`t_timestamp`,`t_tinyblob`,`t_tinyint`,`t_tinytext`,`t_varbinary`,`t_varchar`) VALUES (98185, 8, 1, 'aut', 'd', '2023-02-28', '2023-02-22 10:26:13', 15350, 456, 'red', 65496, 85, 88, '{}', 'iusto', 'repellendus', 'ea', 66, 'Perspiciatis natus nesciunt quia', 83559, 72163, 'qq', 33, 'Perferendis dolor', '16:54:54', '2022-04-25T09:01:09.26', 'aut', 3, 'Sapiente', 'provident', 'explicabo');

SET FOREIGN_KEY_CHECKS = 1;



DROP TABLE IF EXISTS `branches`;
CREATE TABLE `branches`  (
                        `id` int(11) NOT NULL,
                        `name` varchar(255)  DEFAULT NULL,
PRIMARY KEY (`id`) USING BTREE
) ENGINE = InnoDB CHARACTER SET = utf8mb4 COLLATE = utf8mb4_general_ci;

ALTER TABLE branches;

INSERT INTO `branches` (`id`, `name`) VALUES (1, 'AHMEDABAD');
INSERT INTO `branches` (`id`, `name`) VALUES (2, 'VADODARA');
INSERT INTO `branches` (`id`, `name`) VALUES (3, 'RAJKOT');
INSERT INTO `branches` (`id`, `name`) VALUES (4, 'SURAT');


DROP TABLE IF EXISTS `cps`;
CREATE TABLE `cps`  (
                        `id` int(11) NOT NULL,
                        `name` varchar(255)  DEFAULT NULL,
                        `branch_id` int(11) NOT NULL,
PRIMARY KEY (`id`) USING BTREE,
CONSTRAINT `branch_to_cps` FOREIGN KEY (`branch_id`) REFERENCES `branches` (`id`) ON DELETE CASCADE ON UPDATE CASCADE
) ENGINE = InnoDB CHARACTER SET = utf8mb4 COLLATE = utf8mb4_general_ci;

ALTER TABLE cps;

INSERT INTO `cps` (`id`, `name`, `branch_id`) VALUES (1, 'AMIT', 1);
INSERT INTO `cps` (`id`, `name`, `branch_id`) VALUES (2, 'VIKAS', 1);
INSERT INTO `cps` (`id`, `name`, `branch_id`) VALUES (3, 'RAJESH', 2);
INSERT INTO `cps` (`id`, `name`, `branch_id`) VALUES (4, 'SURESH', 2);
INSERT INTO `cps` (`id`, `name`, `branch_id`) VALUES (5, 'ROHAN', 3);
INSERT INTO `cps` (`id`, `name`, `branch_id`) VALUES (6, 'KISHAN', 2);
INSERT INTO `cps` (`id`, `name`, `branch_id`) VALUES (7, 'SHIV', 4);
INSERT INTO `cps` (`id`, `name`, `branch_id`) VALUES (8, 'KRISHNA', 4);



DROP TABLE IF EXISTS `cscs`;
CREATE TABLE `cscs`  (
                        `id` int(11) NOT NULL,
                        `name` varchar(255)  DEFAULT NULL,
                        `branch_id` int(11) NOT NULL,
                        `cp_id` int(11) NOT NULL,
CONSTRAINT `branch_to_cscs` FOREIGN KEY (`branch_id`) REFERENCES `branches` (`id`) ON DELETE CASCADE ON UPDATE CASCADE,
CONSTRAINT `btp` FOREIGN KEY (`cp_id`) REFERENCES `cps` (`id`) ON DELETE CASCADE ON UPDATE CASCADE
) ENGINE = InnoDB CHARACTER SET = utf8mb4 COLLATE = utf8mb4_general_ci;

ALTER TABLE cscs;

INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (1, 'RANIP', 1, 1);
INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (2, 'CHANDKHEDA', 1, 1);
INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (3, 'VADAJ', 2, 2);

INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (4, 'AKOTA', 2, 3);
INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (5, 'GOTARI', 2, 4);
INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (6, 'ALKAPURI', 2, 4);

INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (7, 'MAVDI', 3, 5);
INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (8, 'MADHAPAR', 3, 5);

INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (9, 'PALSANA', 4, 7);
INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (10, 'MAHUVA', 4, 7);
INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (11, 'OLPAD', 4, 8);
INSERT INTO `cscs` (`id`, `name`, `branch_id`, `cp_id`) VALUES (12, 'KAMREJ', 4, 8);
